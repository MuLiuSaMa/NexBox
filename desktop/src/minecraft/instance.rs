//! 实例详情页数据扫描：世界、模组、资源包、光影、原理图、截图与游玩统计。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::fs;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::UNIX_EPOCH;

use super::config::{self, McConfig};
use super::nbt::{self, NbtTag};
use super::servers;

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct InstanceScan {
    pub id: String,
    pub game_dir: String,
    pub play_time_secs: u64,
    pub last_played_at: i64,
    pub worlds: Vec<InstanceWorld>,
    pub servers: Vec<InstanceServer>,
    pub mods: Vec<InstanceMod>,
    pub resourcepacks: Vec<InstanceResource>,
    pub shaderpacks: Vec<InstanceResource>,
    pub schematics: Vec<InstanceResource>,
    pub screenshots: Vec<InstanceScreenshot>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct InstanceWorld {
    pub name: String,
    pub folder: String,
    pub path: String,
    pub icon_path: String,
    pub last_played_at: i64,
    pub gamemode: String,
    pub difficulty: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct InstanceServer {
    pub ip: String,
    pub name: String,
    pub icon: String,
    pub hidden: bool,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct InstanceMod {
    pub name: String,
    pub file_name: String,
    pub path: String,
    pub enabled: bool,
    pub size_bytes: u64,
    pub mod_id: String,
    pub version: String,
    pub description: String,
    pub authors: String,
    pub icon_path: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct InstanceResource {
    pub name: String,
    pub path: String,
    pub size_bytes: u64,
    pub icon_path: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct InstanceScreenshot {
    pub file_name: String,
    pub path: String,
    pub size_bytes: u64,
    pub modified_at: i64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct InstanceStats {
    pub play_time_secs: u64,
    pub last_played_at: i64,
}

fn stats_path(data_dir: &Path) -> PathBuf {
    config::mc_dir(data_dir).join("instance_stats.json")
}

fn load_stats(data_dir: &Path) -> HashMap<String, InstanceStats> {
    fs::read_to_string(stats_path(data_dir))
        .ok()
        .and_then(|text| serde_json::from_str::<HashMap<String, InstanceStats>>(&text).ok())
        .unwrap_or_default()
}

fn save_stats(data_dir: &Path, stats: &HashMap<String, InstanceStats>) -> Result<(), String> {
    let path = stats_path(data_dir);
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建统计目录失败: {e}"))?;
    }
    let text = serde_json::to_string_pretty(stats).map_err(|e| format!("序列化统计失败: {e}"))?;
    fs::write(&path, text).map_err(|e| format!("写入统计失败: {e}"))
}

pub fn record_launch_start(data_dir: &Path, version_id: &str) {
    let id = version_id.trim();
    if id.is_empty() {
        return;
    }
    let mut stats = load_stats(data_dir);
    let entry = stats.entry(id.to_string()).or_default();
    entry.last_played_at = config::now_ms();
    let _ = save_stats(data_dir, &stats);
}

pub fn record_play_time(data_dir: &Path, version_id: &str, secs: u64) {
    let id = version_id.trim();
    if id.is_empty() {
        return;
    }
    let mut stats = load_stats(data_dir);
    let entry = stats.entry(id.to_string()).or_default();
    entry.play_time_secs = entry.play_time_secs.saturating_add(secs);
    entry.last_played_at = config::now_ms();
    let _ = save_stats(data_dir, &stats);
}

fn entry_modified_ms(path: &Path) -> i64 {
    fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn file_size(path: &Path) -> u64 {
    fs::metadata(path)
        .map(|m| if m.is_file() { m.len() } else { 0 })
        .unwrap_or(0)
}

fn strip_ext(name: &str) -> String {
    for ext in [
        ".jar",
        ".zip",
        ".litemod",
        ".litematic",
        ".schematic",
        ".schem",
        ".png",
        ".jpg",
        ".jpeg",
        ".webp",
        ".bmp",
    ] {
        if name.len() > ext.len() && name[name.len() - ext.len()..].eq_ignore_ascii_case(ext) {
            return name[..name.len() - ext.len()].to_string();
        }
    }
    name.to_string()
}

fn parse_world_level(path: &Path) -> (Option<i64>, String, Option<String>) {
    let Ok(bytes) = fs::read(path) else {
        return (None, "survival".to_string(), None);
    };
    let Ok(root) = nbt::parse_nbt(&bytes) else {
        return (None, "survival".to_string(), None);
    };
    let Some(data) = root.get("Data") else {
        return (None, "survival".to_string(), None);
    };
    let last_played = data.get("LastPlayed").and_then(|t| t.as_i64());
    let settings = data.get("difficulty_settings");
    let hardcore = settings
        .and_then(|s| s.get("hardcore"))
        .and_then(|t| t.as_bool())
        .or_else(|| data.get("hardcore").and_then(|t| t.as_bool()))
        .unwrap_or(false);
    let mut difficulty = if let Some(d) = settings
        .and_then(|s| s.get("difficulty"))
        .and_then(|t| t.as_str())
    {
        let lower = d.trim().to_ascii_lowercase();
        if matches!(lower.as_str(), "peaceful" | "easy" | "normal" | "hard") {
            Some(lower)
        } else {
            None
        }
    } else if let Some(v) = data.get("Difficulty").and_then(|t| t.as_i64()) {
        const NAMES: [&str; 4] = ["peaceful", "easy", "normal", "hard"];
        if v >= 0 && (v as usize) < NAMES.len() {
            Some(NAMES[v as usize].to_string())
        } else {
            None
        }
    } else {
        None
    };
    if hardcore {
        difficulty = Some("hardcore".to_string());
    }
    let game_type = data.get("GameType").and_then(|t| t.as_i64()).unwrap_or(0);
    let gamemode = match game_type {
        1 => "creative",
        2 => "adventure",
        3 => "spectator",
        _ => "survival",
    }
    .to_string();
    (last_played, gamemode, difficulty)
}

fn scan_worlds(dir: &Path) -> Vec<InstanceWorld> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_dir() {
            continue;
        }
        let Some(folder) = path.file_name().map(|n| n.to_string_lossy().to_string()) else {
            continue;
        };
        if folder.starts_with('.') {
            continue;
        }
        let icon = path.join("icon.png");
        let icon_path = if icon.is_file() {
            icon.to_string_lossy().to_string()
        } else {
            String::new()
        };
        let level = path.join("level.dat");
        let (nbt_last_played, gamemode, difficulty) = if level.is_file() {
            parse_world_level(&level)
        } else {
            (None, "survival".to_string(), None)
        };
        let last_played_at = nbt_last_played
            .filter(|v| *v > 0)
            .unwrap_or_else(|| {
                if level.is_file() {
                    entry_modified_ms(&level)
                } else {
                    entry_modified_ms(&path)
                }
            });
        out.push(InstanceWorld {
            name: folder.clone(),
            folder,
            path: path.to_string_lossy().to_string(),
            icon_path,
            last_played_at,
            gamemode,
            difficulty,
        });
    }
    out.sort_by(|a, b| {
        b.last_played_at
            .cmp(&a.last_played_at)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

#[derive(Clone, Debug, Default)]
struct ModMeta {
    name: String,
    mod_id: String,
    version: String,
    description: String,
    authors: String,
    icon_entry: String,
}

type ModMetaCacheEntry = (u64, u64, ModMeta);
static MOD_META_CACHE: OnceLock<Mutex<HashMap<String, ModMetaCacheEntry>>> = OnceLock::new();

fn clean_meta_text(raw: &str, limit: usize) -> String {
    let collapsed = raw.split_whitespace().collect::<Vec<_>>().join(" ");
    if collapsed.chars().count() > limit {
        collapsed.chars().take(limit).collect::<String>()
    } else {
        collapsed
    }
}

fn json_str(v: Option<&serde_json::Value>) -> String {
    match v {
        Some(serde_json::Value::String(s)) => s.trim().to_string(),
        Some(serde_json::Value::Number(n)) => n.to_string(),
        _ => String::new(),
    }
}

fn json_icon(v: Option<&serde_json::Value>) -> String {
    match v {
        Some(serde_json::Value::String(s)) => s.trim().to_string(),
        Some(serde_json::Value::Object(map)) => map
            .iter()
            .max_by_key(|(k, _)| k.parse::<u64>().unwrap_or(0))
            .and_then(|(_, value)| value.as_str())
            .unwrap_or("")
            .trim()
            .to_string(),
        _ => String::new(),
    }
}

fn json_authors(v: Option<&serde_json::Value>) -> String {
    let mut names: Vec<String> = Vec::new();
    match v {
        Some(serde_json::Value::Array(arr)) => {
            for item in arr {
                let name = match item {
                    serde_json::Value::String(s) => s.trim().to_string(),
                    serde_json::Value::Object(obj) => json_str(obj.get("name")),
                    _ => String::new(),
                };
                if !name.is_empty() && !names.contains(&name) {
                    names.push(name);
                }
            }
        }
        Some(serde_json::Value::String(s)) => {
            if !s.trim().is_empty() {
                names.push(s.trim().to_string());
            }
        }
        _ => {}
    }
    names.join(", ")
}

fn parse_fabric_meta(text: &str) -> Option<ModMeta> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let id = json_str(v.get("id"));
    let name = json_str(v.get("name"));
    if id.is_empty() && name.is_empty() {
        return None;
    }
    let mut authors = json_authors(v.get("authors"));
    if authors.is_empty() {
        authors = json_authors(v.get("contributors"));
    }
    Some(ModMeta {
        name: if name.is_empty() { id.clone() } else { name },
        mod_id: id,
        version: json_str(v.get("version")),
        description: clean_meta_text(&json_str(v.get("description")), 300),
        authors,
        icon_entry: json_icon(v.get("icon")),
    })
}

fn parse_quilt_meta(text: &str) -> Option<ModMeta> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let loader = v.get("quilt_loader")?;
    let meta_obj = loader.get("metadata");
    let id = json_str(loader.get("id"));
    let name = meta_obj.map(|m| json_str(m.get("name"))).unwrap_or_default();
    if id.is_empty() && name.is_empty() {
        return None;
    }
    let mut authors = meta_obj
        .map(|m| json_authors(m.get("contributors")))
        .unwrap_or_default();
    if authors.is_empty() {
        authors = meta_obj
            .map(|m| json_authors(m.get("authors")))
            .unwrap_or_default();
    }
    Some(ModMeta {
        name: if name.is_empty() { id.clone() } else { name },
        mod_id: id,
        version: json_str(loader.get("version")),
        description: meta_obj
            .map(|m| clean_meta_text(&json_str(m.get("description")), 300))
            .unwrap_or_default(),
        authors,
        icon_entry: json_icon(meta_obj.and_then(|m| m.get("icon"))),
    })
}

fn parse_mcmod_info(text: &str) -> Option<ModMeta> {
    let v: serde_json::Value = serde_json::from_str(text).ok()?;
    let first = if let Some(arr) = v.as_array() {
        arr.first()
    } else {
        v.get("modList")
            .and_then(|m| m.as_array())
            .and_then(|a| a.first())
    }?;
    let id = json_str(first.get("modid"));
    let name = json_str(first.get("name"));
    if id.is_empty() && name.is_empty() {
        return None;
    }
    let mut authors = json_authors(first.get("authorList"));
    if authors.is_empty() {
        authors = json_str(first.get("authors"));
    }
    let mut icon = json_str(first.get("logoFile"));
    if icon.is_empty() {
        icon = json_str(first.get("logo"));
    }
    Some(ModMeta {
        name: if name.is_empty() { id.clone() } else { name },
        mod_id: id,
        version: json_str(first.get("version")),
        description: clean_meta_text(&json_str(first.get("description")), 300),
        authors,
        icon_entry: icon,
    })
}

fn decode_toml_basic(s: &str, basic: bool) -> String {
    if !basic {
        return s.to_string();
    }
    let mut out = String::new();
    let mut chars = s.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '\\' {
            match chars.next() {
                Some('n') => out.push('\n'),
                Some('t') => out.push('\t'),
                Some('r') => out.push('\r'),
                Some('"') => out.push('"'),
                Some('\\') => out.push('\\'),
                Some(other) => out.push(other),
                None => {}
            }
        } else {
            out.push(c);
        }
    }
    out
}

fn toml_parse_value(raw: &str, lines: &[&str], mut i: usize) -> (String, usize) {
    let trimmed = raw.trim();
    if trimmed.starts_with("'''") || trimmed.starts_with("\"\"\"") {
        let quote = &trimmed[..3];
        let basic = quote == "\"\"\"";
        let rest = trimmed[3..].to_string();
        let mut out = String::new();
        if let Some(pos) = rest.find(quote) {
            out.push_str(&rest[..pos]);
            return (decode_toml_basic(&out, basic), i);
        }
        if !rest.trim().is_empty() {
            out.push_str(&rest);
        }
        while i < lines.len() {
            let line = lines[i];
            i += 1;
            if let Some(pos) = line.find(quote) {
                if !out.is_empty() && !out.ends_with('\n') {
                    out.push('\n');
                }
                out.push_str(&line[..pos]);
                break;
            }
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(line);
        }
        let out = out.trim_matches('\n').to_string();
        return (decode_toml_basic(&out, basic), i);
    }
    if trimmed.starts_with('"') {
        let mut out = String::new();
        let mut chars = trimmed[1..].chars().peekable();
        while let Some(c) = chars.next() {
            match c {
                '\\' => match chars.next() {
                    Some('n') => out.push('\n'),
                    Some('t') => out.push('\t'),
                    Some('r') => out.push('\r'),
                    Some('"') => out.push('"'),
                    Some('\\') => out.push('\\'),
                    Some(other) => out.push(other),
                    None => {}
                },
                '"' => break,
                _ => out.push(c),
            }
        }
        return (out, i);
    }
    if trimmed.starts_with('\'') {
        let rest = &trimmed[1..];
        if let Some(pos) = rest.find('\'') {
            return (rest[..pos].to_string(), i);
        }
        return (rest.to_string(), i);
    }
    let no_comment = trimmed.split('#').next().unwrap_or(trimmed).trim();
    (no_comment.to_string(), i)
}

fn parse_mods_toml(text: &str) -> Option<ModMeta> {
    let lines: Vec<&str> = text.lines().collect();
    let mut meta = ModMeta::default();
    let mut in_mods = false;
    let mut seen_mods = false;
    let mut i = 0usize;
    while i < lines.len() {
        let raw = lines[i].trim();
        i += 1;
        if raw.is_empty() || raw.starts_with('#') {
            continue;
        }
        if raw.starts_with("[[") {
            let head = raw.split('#').next().unwrap_or(raw).trim();
            let sec = head.trim_matches(|c| c == '[' || c == ']').trim();
            if sec.eq_ignore_ascii_case("mods") {
                if seen_mods {
                    break;
                }
                in_mods = true;
                seen_mods = true;
            } else if in_mods {
                break;
            }
            continue;
        }
        if raw.starts_with('[') {
            if in_mods {
                break;
            }
            continue;
        }
        if !in_mods {
            continue;
        }
        let Some((k, v)) = raw.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let (val, next_i) = toml_parse_value(v, &lines, i);
        i = next_i;
        match key {
            "modId" => meta.mod_id = val.trim().to_string(),
            "displayName" => meta.name = val.trim().to_string(),
            "version" => meta.version = val.trim().to_string(),
            "logoFile" => meta.icon_entry = val.trim().to_string(),
            "description" => meta.description = clean_meta_text(&val, 300),
            "authors" => meta.authors = val.trim().to_string(),
            _ => {}
        }
    }
    if meta.name.is_empty() {
        meta.name = meta.mod_id.clone();
    }
    if meta.name.is_empty() {
        return None;
    }
    Some(meta)
}

fn is_image_name(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    [".png", ".jpg", ".jpeg", ".webp", ".gif"]
        .iter()
        .any(|ext| lower.ends_with(ext))
}

fn find_mod_icon_entry(names: &[String], meta: &ModMeta) -> Option<String> {
    let mut candidates: Vec<String> = Vec::new();
    let icon = meta
        .icon_entry
        .trim()
        .trim_start_matches("./")
        .trim_start_matches('/')
        .replace('\\', "/");
    if !icon.is_empty() && is_image_name(&icon) {
        candidates.push(icon.clone());
        if !icon.contains('/') && !meta.mod_id.is_empty() {
            candidates.push(format!("assets/{}/{}", meta.mod_id, icon));
        }
    }
    if !meta.mod_id.is_empty() {
        candidates.push(format!("assets/{}/icon.png", meta.mod_id));
        candidates.push(format!("assets/{}/logo.png", meta.mod_id));
        candidates.push(format!("assets/{}/icon.jpg", meta.mod_id));
    }
    for fixed in ["icon.png", "logo.png", "pack.png", "mod_icon.png", "assets/icon.png"] {
        candidates.push(fixed.to_string());
    }
    for cand in &candidates {
        if let Some(found) = names.iter().find(|n| n.eq_ignore_ascii_case(cand)) {
            if is_image_name(found) {
                return Some(found.clone());
            }
        }
    }
    let mut fallback: Vec<&String> = names
        .iter()
        .filter(|n| {
            if !is_image_name(n) {
                return false;
            }
            let l = n.to_ascii_lowercase();
            l.ends_with("/icon.png")
                || l.ends_with("/logo.png")
                || l.ends_with("/icon.jpg")
                || l.ends_with("/logo.jpg")
        })
        .collect();
    fallback.sort_by_key(|n| n.len());
    fallback.first().map(|n| n.to_string())
}

fn zip_read_text(zip: &mut zip::ZipArchive<fs::File>, name: &str, limit: u64) -> Option<String> {
    let mut entry = zip.by_name(name).ok()?;
    if entry.size() > limit {
        return None;
    }
    let mut buf = Vec::new();
    entry.read_to_end(&mut buf).ok()?;
    if buf.is_empty() || buf.len() as u64 > limit {
        return None;
    }
    String::from_utf8(buf).ok()
}

fn zip_read_bytes(zip: &mut zip::ZipArchive<fs::File>, name: &str, limit: u64) -> Option<Vec<u8>> {
    let mut entry = zip.by_name(name).ok()?;
    if entry.size() == 0 || entry.size() > limit {
        return None;
    }
    let mut buf = Vec::with_capacity(entry.size() as usize);
    entry.read_to_end(&mut buf).ok()?;
    if buf.is_empty() || buf.len() as u64 > limit {
        return None;
    }
    Some(buf)
}

fn parse_mod_meta(path: &Path) -> ModMeta {
    let Ok(file) = fs::File::open(path) else {
        return ModMeta::default();
    };
    let Ok(mut zip) = zip::ZipArchive::new(file) else {
        return ModMeta::default();
    };
    let names: Vec<String> = zip.file_names().map(|s| s.to_string()).collect();
    let sources: [(&str, u8); 5] = [
        ("fabric.mod.json", 0),
        ("quilt.mod.json", 1),
        ("META-INF/neoforge.mods.toml", 2),
        ("META-INF/mods.toml", 2),
        ("mcmod.info", 3),
    ];
    let mut meta = ModMeta::default();
    for (entry_name, kind) in sources {
        let Some(actual) = names
            .iter()
            .find(|n| n.eq_ignore_ascii_case(entry_name))
            .cloned()
        else {
            continue;
        };
        let Some(text) = zip_read_text(&mut zip, &actual, 1024 * 1024) else {
            continue;
        };
        let text = text.trim_start_matches('﻿');
        let parsed = match kind {
            0 => parse_fabric_meta(text),
            1 => parse_quilt_meta(text),
            2 => parse_mods_toml(text),
            _ => parse_mcmod_info(text),
        };
        if let Some(p) = parsed {
            meta = p;
            break;
        }
    }
    meta.icon_entry = find_mod_icon_entry(&names, &meta).unwrap_or_default();
    meta
}

fn fnv1a_hex(s: &str) -> String {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    format!("{:016x}", h)
}

fn scan_mod_meta_cached(path: &Path, len: u64, mtime_ms: u64) -> ModMeta {
    let key = path.to_string_lossy().to_string();
    let cache = MOD_META_CACHE.get_or_init(|| Mutex::new(HashMap::<String, ModMetaCacheEntry>::new()));
    if let Ok(map) = cache.lock() {
        if let Some((l, t, meta)) = map.get(&key) {
            if *l == len && *t == mtime_ms {
                return meta.clone();
            }
        }
    }
    let meta = parse_mod_meta(path);
    if let Ok(mut map) = cache.lock() {
        map.insert(key, (len, mtime_ms, meta.clone()));
    }
    meta
}

fn extract_mod_icon(jar: &Path, cache_dir: &Path, fingerprint: &str, entry: &str) -> String {
    let entry = entry
        .trim()
        .trim_start_matches("./")
        .trim_start_matches('/')
        .replace('\\', "/");
    if entry.is_empty() || !is_image_name(&entry) {
        return String::new();
    }
    let ext = Path::new(&entry)
        .extension()
        .and_then(|e| e.to_str())
        .map(|e| e.to_ascii_lowercase())
        .unwrap_or_default();
    if !matches!(ext.as_str(), "png" | "jpg" | "jpeg" | "webp" | "gif") {
        return String::new();
    }
    let key = fnv1a_hex(&format!("{}|{}|{}", jar.to_string_lossy(), fingerprint, entry));
    let dest = cache_dir.join(format!("mod-{}.{}", key, ext));
    if dest.is_file() {
        return dest.to_string_lossy().to_string();
    }
    let Ok(file) = fs::File::open(jar) else {
        return String::new();
    };
    let Ok(mut zip) = zip::ZipArchive::new(file) else {
        return String::new();
    };
    let actual = zip
        .file_names()
        .find(|n| n.eq_ignore_ascii_case(&entry))
        .map(|s| s.to_string());
    let Some(actual) = actual else {
        return String::new();
    };
    let Some(bytes) = zip_read_bytes(&mut zip, &actual, 2 * 1024 * 1024) else {
        return String::new();
    };
    if image::guess_format(&bytes).is_err() {
        return String::new();
    }
    if fs::create_dir_all(cache_dir).is_err() {
        return String::new();
    }
    let tmp = cache_dir.join(format!("mod-{}.{}.tmp", key, ext));
    if fs::write(&tmp, &bytes).is_err() {
        return String::new();
    }
    if fs::rename(&tmp, &dest).is_err() {
        let _ = fs::copy(&tmp, &dest);
        let _ = fs::remove_file(&tmp);
    }
    if dest.is_file() {
        dest.to_string_lossy().to_string()
    } else {
        String::new()
    }
}

fn scan_mods(dir: &Path, icon_cache_dir: &Path) -> Vec<InstanceMod> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(file_name) = path.file_name().map(|n| n.to_string_lossy().to_string()) else {
            continue;
        };
        if file_name.starts_with('.') {
            continue;
        }
        let enabled = !file_name.to_lowercase().ends_with(".disabled");
        let base = if enabled {
            file_name.as_str()
        } else {
            &file_name[..file_name.len().saturating_sub(".disabled".len())]
        };
        let base_lower = base.to_lowercase();
        if !(base_lower.ends_with(".jar")
            || base_lower.ends_with(".zip")
            || base_lower.ends_with(".litemod"))
        {
            continue;
        }
        let fs_meta = fs::metadata(&path).ok();
        let size_bytes = fs_meta.as_ref().map(|m| m.len()).unwrap_or(0);
        let mtime_ms = fs_meta
            .as_ref()
            .and_then(|m| m.modified().ok())
            .and_then(|t| t.duration_since(UNIX_EPOCH).ok())
            .map(|d| d.as_millis() as u64)
            .unwrap_or(0);
        let parsed = scan_mod_meta_cached(&path, size_bytes, mtime_ms);
        let fallback_name = strip_ext(base);
        let name = if parsed.name.trim().is_empty() {
            fallback_name
        } else {
            parsed.name.trim().to_string()
        };
        let icon_path = if parsed.icon_entry.trim().is_empty() {
            String::new()
        } else {
            extract_mod_icon(
                &path,
                icon_cache_dir,
                &format!("{}:{}", size_bytes, mtime_ms),
                &parsed.icon_entry,
            )
        };
        out.push(InstanceMod {
            name,
            file_name,
            path: path.to_string_lossy().to_string(),
            enabled,
            size_bytes,
            mod_id: parsed.mod_id,
            version: parsed.version,
            description: parsed.description,
            authors: parsed.authors,
            icon_path,
        });
    }
    out.sort_by(|a, b| {
        b.enabled
            .cmp(&a.enabled)
            .then_with(|| a.name.to_lowercase().cmp(&b.name.to_lowercase()))
    });
    out
}

fn scan_resources(
    dir: &Path,
    exts: &[&str],
    allow_dirs: bool,
    with_icon: bool,
) -> Vec<InstanceResource> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        let Some(file_name) = path.file_name().map(|n| n.to_string_lossy().to_string()) else {
            continue;
        };
        if file_name.starts_with('.') {
            continue;
        }
        let is_dir = path.is_dir();
        if is_dir {
            if !allow_dirs {
                continue;
            }
        } else {
            if !path.is_file() {
                continue;
            }
            let lower = file_name.to_lowercase();
            if !exts.iter().any(|ext| lower.ends_with(&format!(".{ext}"))) {
                continue;
            }
        }
        let name = if is_dir {
            file_name
        } else {
            strip_ext(&file_name)
        };
        let icon_path = if with_icon && is_dir {
            let icon = path.join("pack.png");
            if icon.is_file() {
                icon.to_string_lossy().to_string()
            } else {
                String::new()
            }
        } else {
            String::new()
        };
        out.push(InstanceResource {
            name,
            path: path.to_string_lossy().to_string(),
            size_bytes: if is_dir { 0 } else { file_size(&path) },
            icon_path,
        });
    }
    out.sort_by(|a, b| a.name.to_lowercase().cmp(&b.name.to_lowercase()));
    out
}

fn scan_screenshots(dir: &Path) -> Vec<InstanceScreenshot> {
    let Ok(entries) = fs::read_dir(dir) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() {
            continue;
        }
        let Some(file_name) = path.file_name().map(|n| n.to_string_lossy().to_string()) else {
            continue;
        };
        if file_name.starts_with('.') {
            continue;
        }
        let lower = file_name.to_lowercase();
        if !(lower.ends_with(".png")
            || lower.ends_with(".jpg")
            || lower.ends_with(".jpeg")
            || lower.ends_with(".webp")
            || lower.ends_with(".bmp"))
        {
            continue;
        }
        out.push(InstanceScreenshot {
            file_name,
            path: path.to_string_lossy().to_string(),
            size_bytes: file_size(&path),
            modified_at: entry_modified_ms(&path),
        });
    }
    out.sort_by(|a, b| b.modified_at.cmp(&a.modified_at));
    out.truncate(200);
    out
}

fn servers_dat_path(game_dir: &Path) -> PathBuf {
    game_dir.join("servers.dat")
}

fn servers_from_root(root: &NbtTag) -> Vec<InstanceServer> {
    let Some(list) = root.get("Servers").and_then(|t| t.list_items()) else {
        return Vec::new();
    };
    let mut out = Vec::new();
    for entry in list {
        let Some(ip) = entry
            .get("ip")
            .and_then(|t| t.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
        else {
            continue;
        };
        let name = entry
            .get("name")
            .and_then(|t| t.as_str())
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .unwrap_or(ip)
            .to_string();
        let icon = entry
            .get("icon")
            .and_then(|t| t.as_str())
            .unwrap_or("")
            .to_string();
        let hidden = entry
            .get("hidden")
            .and_then(|t| t.as_bool())
            .unwrap_or(false);
        out.push(InstanceServer {
            ip: ip.to_string(),
            name,
            icon,
            hidden,
        });
    }
    out
}

fn scan_servers(game_dir: &Path) -> Vec<InstanceServer> {
    let path = servers_dat_path(game_dir);
    let Ok(bytes) = fs::read(&path) else {
        return Vec::new();
    };
    let Ok(root) = nbt::parse_nbt(&bytes) else {
        return Vec::new();
    };
    let mut list = servers_from_root(&root);
    list.retain(|s| !s.hidden);
    list
}

fn load_servers_root(path: &Path) -> Result<NbtTag, String> {
    if !path.exists() {
        return Ok(NbtTag::Compound(Vec::new()));
    }
    let bytes = fs::read(path).map_err(|e| format!("读取 servers.dat 失败: {e}"))?;
    let root = nbt::parse_nbt(&bytes)?;
    if !matches!(root, NbtTag::Compound(_)) {
        return Err("servers.dat 格式无效".to_string());
    }
    Ok(root)
}

fn save_servers_root(path: &Path, root: &NbtTag) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败: {e}"))?;
    }
    fs::write(path, nbt::write_nbt_root(root))
        .map_err(|e| format!("写入 servers.dat 失败: {e}"))
}

pub fn add_server(
    cfg: &McConfig,
    version_id: &str,
    name: &str,
    address: &str,
) -> Result<Vec<InstanceServer>, String> {
    let id = version_id.trim();
    if id.is_empty() {
        return Err("缺少实例 ID".to_string());
    }
    let addr = address.trim();
    servers::parse_address(addr)?;
    let game_dir = cfg.with_instance_settings(id).effective_game_dir(id);
    let path = servers_dat_path(&game_dir);
    let mut root = load_servers_root(&path)?;
    let valid_list = matches!(
        root.get("Servers"),
        Some(&NbtTag::List { elem_type: 10, .. })
    );
    if !valid_list {
        root.set(
            "Servers",
            NbtTag::List {
                elem_type: 10,
                items: Vec::new(),
            },
        );
    }
    let Some(list) = root.get_mut("Servers").and_then(|t| t.list_items_mut()) else {
        return Err("servers.dat 格式无效".to_string());
    };
    if list.iter().any(|entry| {
        entry
            .get("ip")
            .and_then(|t| t.as_str())
            .map(|ip| ip.trim().eq_ignore_ascii_case(addr))
            .unwrap_or(false)
    }) {
        return Err("duplicate".to_string());
    }
    let final_name = if name.trim().is_empty() {
        addr.to_string()
    } else {
        name.trim().to_string()
    };
    let mut entry = NbtTag::Compound(Vec::new());
    entry.set("name", NbtTag::String(final_name));
    entry.set("ip", NbtTag::String(addr.to_string()));
    entry.set("hidden", NbtTag::Byte(0));
    list.push(entry);
    save_servers_root(&path, &root)?;
    let mut visible = servers_from_root(&root);
    visible.retain(|s| !s.hidden);
    Ok(visible)
}

pub fn delete_server(
    cfg: &McConfig,
    version_id: &str,
    address: &str,
) -> Result<Vec<InstanceServer>, String> {
    let id = version_id.trim();
    if id.is_empty() {
        return Err("缺少实例 ID".to_string());
    }
    let addr = address.trim();
    let game_dir = cfg.with_instance_settings(id).effective_game_dir(id);
    let path = servers_dat_path(&game_dir);
    if !path.exists() {
        return Ok(Vec::new());
    }
    let mut root = load_servers_root(&path)?;
    if let Some(list) = root.get_mut("Servers").and_then(|t| t.list_items_mut()) {
        list.retain(|entry| {
            entry
                .get("ip")
                .and_then(|t| t.as_str())
                .map(|ip| !ip.trim().eq_ignore_ascii_case(addr))
                .unwrap_or(true)
        });
    }
    save_servers_root(&path, &root)?;
    let mut visible = servers_from_root(&root);
    visible.retain(|s| !s.hidden);
    Ok(visible)
}

pub fn world_data(
    cfg: &McConfig,
    version_id: &str,
    folder: &str,
) -> Result<serde_json::Value, String> {
    let id = version_id.trim();
    let folder = folder.trim();
    if folder.is_empty()
        || folder.contains('/')
        || folder.contains('\\')
        || folder.contains("..")
    {
        return Err("无效的世界文件夹".to_string());
    }
    let game_dir = cfg.with_instance_settings(id).effective_game_dir(id);
    let path = game_dir.join("saves").join(folder).join("level.dat");
    let bytes = fs::read(&path).map_err(|_| "未找到世界数据文件 level.dat".to_string())?;
    let root = nbt::parse_nbt(&bytes)?;
    let mut map = serde_json::Map::new();
    map.insert("level.dat".to_string(), nbt::to_json(&root));
    Ok(serde_json::Value::Object(map))
}

pub fn scan_instance(data_dir: &Path, cfg: &McConfig, version_id: &str) -> InstanceScan {
    let id = version_id.trim();
    let effective = cfg.with_instance_settings(id);
    let game_dir = effective.effective_game_dir(id);
    let stats = load_stats(data_dir);
    let stat = stats.get(id).cloned().unwrap_or_default();
    InstanceScan {
        id: id.to_string(),
        game_dir: game_dir.to_string_lossy().to_string(),
        play_time_secs: stat.play_time_secs,
        last_played_at: stat.last_played_at,
        worlds: scan_worlds(&game_dir.join("saves")),
        servers: scan_servers(&game_dir),
        mods: scan_mods(
            &game_dir.join("mods"),
            &config::cache_dir(data_dir).join("mod_icons"),
        ),
        resourcepacks: scan_resources(&game_dir.join("resourcepacks"), &["zip"], true, true),
        shaderpacks: scan_resources(&game_dir.join("shaderpacks"), &["zip"], true, false),
        schematics: scan_resources(
            &game_dir.join("schematics"),
            &["schematic", "litematic", "schem"],
            false,
            false,
        ),
        screenshots: scan_screenshots(&game_dir.join("screenshots")),
    }
}

pub fn toggle_mod(
    cfg: &McConfig,
    version_id: &str,
    file_name: &str,
    enable: bool,
) -> Result<(), String> {
    let id = version_id.trim();
    let game_dir = cfg.with_instance_settings(id).effective_game_dir(id);
    let mods_dir = game_dir.join("mods");
    let raw = Path::new(file_name)
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(|| "无效的模组文件名".to_string())?;
    let src = mods_dir.join(raw);
    if !src.is_file() {
        return Err("模组文件不存在".to_string());
    }
    let lower = raw.to_lowercase();
    let (base, enabled) = if lower.ends_with(".disabled") {
        (raw[..raw.len() - ".disabled".len()].to_string(), false)
    } else {
        (raw.to_string(), true)
    };
    if enable == enabled {
        return Ok(());
    }
    let dst_name = if enable {
        base
    } else {
        format!("{raw}.disabled")
    };
    let dst = mods_dir.join(dst_name);
    if dst.exists() {
        return Err("目标文件已存在".to_string());
    }
    fs::rename(&src, &dst).map_err(|e| format!("修改模组状态失败: {e}"))
}
