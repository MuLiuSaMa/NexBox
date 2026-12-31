//! i18n runtime with zh fallback and `{{var}}` interpolation (matches `src/lib/i18n.ts`).
//!
//! The default language (`zh`) is embedded (`i18n_data::ZH`); the other five are read on demand
//! from `i18n/<lang>.txt` beside the exe (written by `build.rs`, verified against the compiled-in
//! `i18n_data::EXTERNAL` length + FNV-1a manifest) and fall back to zh when missing or corrupt.

use std::collections::HashMap;
use std::sync::{Mutex, OnceLock, RwLock};

use crate::i18n_data;

static CURRENT_LANG: OnceLock<RwLock<String>> = OnceLock::new();
static CURRENT_MODE: OnceLock<RwLock<String>> = OnceLock::new();

fn lang_cell() -> &'static RwLock<String> {
    CURRENT_LANG.get_or_init(|| RwLock::new(resolve_initial_lang()))
}

fn mode_cell() -> &'static RwLock<String> {
    CURRENT_MODE.get_or_init(|| RwLock::new("system".to_string()))
}

fn resolve_initial_lang() -> String {
    let sys = system_lang_code();
    let mode = read_saved_mode().unwrap_or_else(|| "system".to_string());
    if mode == "system" {
        return sys;
    }
    if is_supported(&mode) {
        mode
    } else {
        "zh".to_string()
    }
}

fn read_saved_mode() -> Option<String> {
    let store = crate::api::ctx().store("settings.json").ok()?;
    store
        .get("nexbox_language_mode")
        .and_then(|v| v.as_str().map(|s| s.to_string()))
}

pub fn is_supported(code: &str) -> bool {
    code == "zh" || i18n_data::EXTERNAL.iter().any(|(l, _, _, _)| *l == code)
}

pub fn system_lang_code() -> String {
    let loc = nexbox_lib::host::native_sys::system_locale();
    let map = [
        ("zh-Hans", "zh"),
        ("zh-Hant", "zh-TW"),
        ("zh-CN", "zh"),
        ("zh-SG", "zh"),
        ("zh-HK", "zh-TW"),
        ("zh-TW", "zh-TW"),
        ("zh-MO", "zh-TW"),
        ("en", "en"),
        ("fr", "fr"),
        ("ja", "ja"),
        ("de", "de"),
    ];
    for (k, v) in map {
        if loc == k || (k != "en" && loc.starts_with(k)) || (k == "en" && loc.starts_with("en")) {
            return v.to_string();
        }
    }
    "zh".to_string()
}

pub fn set_mode(mode: &str) {
    let mode = if mode == "system" || is_supported(mode) { mode } else { "system" };
    if let Ok(mut g) = mode_cell().write() {
        *g = mode.to_string();
    }
    let resolved = if mode == "system" { system_lang_code() } else { mode.to_string() };
    if let Ok(mut g) = lang_cell().write() {
        *g = resolved;
    }
    if let Ok(store) = crate::api::ctx().store("settings.json") {
        store.set("nexbox_language_mode", serde_json::Value::String(mode.to_string()));
        let _ = store.save();
    }
}

pub fn current_mode() -> String {
    mode_cell().read().map(|g| g.clone()).unwrap_or_else(|_| "system".into())
}

pub fn current_lang() -> String {
    lang_cell().read().map(|g| g.clone()).unwrap_or_else(|_| "zh".into())
}

fn lookup_in(table: &'static [(&'static str, &'static str)], key: &str) -> Option<&'static str> {
    table
        .binary_search_by_key(&key, |(k, _)| *k)
        .ok()
        .map(|i| table[i].1)
}

fn fnv1a_128(bytes: &[u8]) -> (u64, u64) {
    const OFFSET_BASIS: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;
    let mut hash = OFFSET_BASIS;
    for &byte in bytes {
        hash ^= u128::from(byte);
        hash = hash.wrapping_mul(PRIME);
    }
    ((hash >> 64) as u64, hash as u64)
}

fn unescape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(c) = chars.next() {
        if c != '\\' {
            out.push(c);
            continue;
        }
        match chars.next() {
            Some('n') => out.push('\n'),
            Some('r') => out.push('\r'),
            Some('t') => out.push('\t'),
            Some('\\') => out.push('\\'),
            Some(other) => {
                out.push('\\');
                out.push(other);
            }
            None => out.push('\\'),
        }
    }
    out
}

fn i18n_dir() -> Option<std::path::PathBuf> {
    let exe = std::env::current_exe().ok()?;
    let dir = exe.parent()?.join("i18n");
    if dir.is_dir() { Some(dir) } else { None }
}

fn load_external_table(lang: &str) -> Option<&'static HashMap<&'static str, &'static str>> {
    let (_, expected_len, h1, h2) = i18n_data::EXTERNAL.iter().find(|(l, _, _, _)| *l == lang)?;
    let Some(dir) = i18n_dir() else {
        log::warn!("[i18n] 缺少语言包目录 i18n/（回退 zh）");
        return None;
    };
    let path = dir.join(format!("{lang}.txt"));
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            log::warn!("[i18n] 读取语言文件失败 {}: {e}（回退 zh）", path.display());
            return None;
        }
    };
    if bytes.len() != *expected_len {
        log::warn!(
            "[i18n] 语言文件长度不符 {}: {} != {}（回退 zh）",
            path.display(),
            bytes.len(),
            expected_len
        );
        return None;
    }
    let (a, b) = fnv1a_128(&bytes);
    if a != *h1 || b != *h2 {
        log::warn!("[i18n] 语言文件校验失败 {}（回退 zh）", path.display());
        return None;
    }
    let text = String::from_utf8(bytes).ok()?;
    let mut map: HashMap<&'static str, &'static str> = HashMap::new();
    for line in text.split('\n') {
        if line.is_empty() {
            continue;
        }
        let Some((k, v)) = line.split_once('\t') else { continue };
        let k: &'static str = Box::leak(unescape(k).into_boxed_str());
        let v: &'static str = Box::leak(unescape(v).into_boxed_str());
        map.insert(k, v);
    }
    let leaked: &'static HashMap<&'static str, &'static str> = Box::leak(Box::new(map));
    Some(leaked)
}

fn external_table(lang: &str) -> Option<&'static HashMap<&'static str, &'static str>> {
    static TABLES: OnceLock<Mutex<HashMap<String, Option<&'static HashMap<&'static str, &'static str>>>>> =
        OnceLock::new();
    let cache = TABLES.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some(v) = map.get(lang) {
            return *v;
        }
    }
    let loaded = load_external_table(lang);
    if let Ok(mut map) = cache.lock() {
        map.insert(lang.to_string(), loaded);
    }
    loaded
}

pub fn get_raw(key: &str) -> Option<&'static str> {
    // Borrow the language without cloning the String: `t()` runs on the UI build path.
    let guard = lang_cell().read().ok();
    let lang = guard.as_deref().map(String::as_str).unwrap_or("zh");
    if lang != "zh" {
        if let Some(table) = external_table(lang) {
            if let Some(v) = table.get(key) {
                return Some(*v);
            }
        }
    }
    lookup_in(i18n_data::ZH, key)
}

/// Translate a dot-separated key with optional fallback default and `{name}` / `{{name}}` replacements.
pub fn t(key: &str) -> String {
    get_raw(key).unwrap_or(key).to_string()
}

pub fn tf(key: &str, vars: &[(&str, &str)]) -> String {
    let mut s = t(key);
    for (k, v) in vars {
        s = s.replace(&format!("{{{{{k}}}}}"), v);
        s = s.replace(&format!("{{{k}}}"), v);
    }
    s
}
