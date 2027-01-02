//! Java 运行时检测：注册表 / 环境变量 / PATH / 常见厂商目录。

use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use super::config::normalize_path;

#[cfg(windows)]
use std::os::windows::process::CommandExt;
#[cfg(windows)]
const CREATE_NO_WINDOW: u32 = 0x08000000;

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct JavaInfo {
    pub name: String,
    pub path: String,
    pub version: String,
    pub major: u32,
    pub vendor: String,
    pub arch: String,
    pub is_lts: bool,
    pub is_user_added: bool,
}

/// 把 `1.8.0_411` / `17.0.9` / `21` / `21-ea` 解析成主版本号。
pub fn parse_major(version: &str) -> u32 {
    let v = version.trim().trim_matches('"');
    let v = v.strip_prefix("java version ").unwrap_or(v);
    let v = v.trim_matches('"');
    let mut parts = v.split(|c| c == '.' || c == '_' || c == '-' || c == '+');
    let first = parts.next().unwrap_or("");
    if first == "1" {
        return parts.next().and_then(|s| s.parse::<u32>().ok()).unwrap_or(0);
    }
    first.parse::<u32>().unwrap_or(0)
}

/// 解析 `java -version` 的输出（stderr 或 stdout）。
pub fn parse_version_output(output: &str) -> Option<String> {
    for line in output.lines() {
        let line = line.trim();
        if let Some(idx) = line.find("version \"") {
            let rest = &line[idx + "version \"".len()..];
            if let Some(end) = rest.find('"') {
                return Some(rest[..end].to_string());
            }
        }
    }
    None
}

fn release_field(text: &str, key: &str) -> Option<String> {
    for line in text.lines() {
        let line = line.trim();
        if let Some(rest) = line.strip_prefix(key) {
            let rest = rest.trim_start_matches('=').trim();
            return Some(rest.trim_matches('"').to_string());
        }
    }
    None
}

fn java_exe_in(dir: &Path) -> Option<PathBuf> {
    if dir.is_file() {
        return Some(dir.to_path_buf());
    }
    for name in ["javaw.exe", "java.exe"] {
        let p = dir.join("bin").join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    None
}

/// 读取 Java 安装目录下的 `release` 文件，失败时回退到执行 `-version`。
pub fn inspect_java(exe_path: &Path) -> Option<JavaInfo> {
    let exe = java_exe_in(exe_path)?;
    let home = exe.parent()?.parent()?;
    let mut version = String::new();
    let mut vendor = String::new();
    let mut arch = String::new();
    if let Ok(text) = std::fs::read_to_string(home.join("release")) {
        version = release_field(&text, "JAVA_VERSION").unwrap_or_default();
        vendor = release_field(&text, "IMPLEMENTOR").unwrap_or_default();
        arch = release_field(&text, "OS_ARCH").unwrap_or_default();
    }
    if version.is_empty() {
        let mut cmd = Command::new(&exe);
        cmd.arg("-version");
        #[cfg(windows)]
        cmd.creation_flags(CREATE_NO_WINDOW);
        let out = cmd.output().ok()?;
        let text = format!(
            "{}\n{}",
            String::from_utf8_lossy(&out.stderr),
            String::from_utf8_lossy(&out.stdout)
        );
        version = parse_version_output(&text).unwrap_or_default();
        if vendor.is_empty() {
            for v in ["Temurin", "Adoptium", "Microsoft", "Oracle", "Zulu", "Corretto", "Liberica", "BellSoft", "OpenJDK"] {
                if text.contains(v) {
                    vendor = v.to_string();
                    break;
                }
            }
        }
    }
    if version.is_empty() {
        return None;
    }
    let major = parse_major(&version);
    if major == 0 {
        return None;
    }
    if arch.is_empty() {
        arch = if cfg!(target_pointer_width = "64") { "x86_64".into() } else { "x86".into() };
    }
    let is_jdk = exe
        .parent()
        .map(|bin| {
            bin.join(if cfg!(windows) { "javac.exe" } else { "javac" })
                .is_file()
        })
        .unwrap_or(false);
    let name = format!("{} {}", if is_jdk { "JDK" } else { "JRE" }, version);
    let is_lts = matches!(major, 8 | 11 | 17 | 21 | 25);
    Some(JavaInfo {
        name,
        path: normalize_path(exe.to_string_lossy().as_ref()),
        version,
        major,
        vendor,
        arch,
        is_lts,
        is_user_added: false,
    })
}

fn push_candidate(out: &mut Vec<PathBuf>, p: PathBuf) {
    if p.exists() {
        out.push(p);
    }
}

fn scan_vendor_dir(out: &mut Vec<PathBuf>, base: &Path) {
    let Ok(entries) = std::fs::read_dir(base) else { return };
    for entry in entries.flatten() {
        let p = entry.path();
        if p.is_dir() {
            push_candidate(out, p);
        }
    }
}

#[cfg(windows)]
fn registry_java_homes() -> Vec<PathBuf> {
    use winreg::enums::*;
    use winreg::RegKey;
    let mut homes = Vec::new();
    let roots = [
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\JavaSoft\JDK"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\JavaSoft\JRE"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\JavaSoft\Java Development Kit"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\JavaSoft\Java Runtime Environment"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\JavaSoft\JDK"),
        (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\JavaSoft\JRE"),
    ];
    for (root, sub) in roots {
        if let Ok(key) = RegKey::predef(root).open_subkey(sub) {
            if let Ok(cur) = key.get_value::<String, _>("CurrentVersion") {
                if let Ok(vkey) = key.open_subkey(&cur) {
                    if let Ok(home) = vkey.get_value::<String, _>("JavaHome") {
                        homes.push(PathBuf::from(home));
                    }
                }
            }
            if let Ok(keys) = key.enum_keys().collect::<Result<Vec<_>, _>>() {
                for k in keys {
                    if let Ok(vkey) = key.open_subkey(&k) {
                        if let Ok(home) = vkey.get_value::<String, _>("JavaHome") {
                            homes.push(PathBuf::from(home));
                        }
                    }
                }
            }
        }
    }
    homes
}

#[cfg(not(windows))]
fn registry_java_homes() -> Vec<PathBuf> {
    Vec::new()
}

/// 扫描本机所有可用 Java（含用户手动添加的额外路径），按主版本从高到低排序并去重。
pub fn detect_javas(extra_paths: &[String]) -> Vec<JavaInfo> {
    let extra_paths: Vec<String> = extra_paths
        .iter()
        .map(|p| normalize_path(p))
        .filter(|p| !p.is_empty())
        .collect();
    let extra_set: HashSet<String> = extra_paths.iter().map(|p| p.to_lowercase()).collect();
    let mut candidates: Vec<PathBuf> = Vec::new();
    for extra in &extra_paths {
        push_candidate(&mut candidates, PathBuf::from(extra.as_str()));
    }
    if let Ok(jh) = std::env::var("JAVA_HOME") {
        if !jh.trim().is_empty() {
            push_candidate(&mut candidates, PathBuf::from(jh));
        }
    }
    if let Ok(path_var) = std::env::var("PATH") {
        for dir in std::env::split_paths(&path_var) {
            for name in ["java.exe", "javaw.exe"] {
                let p = dir.join(name);
                if p.is_file() {
                    candidates.push(p);
                }
            }
        }
    }
    for home in registry_java_homes() {
        push_candidate(&mut candidates, home);
    }

    let mut dirs: Vec<PathBuf> = Vec::new();
    let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
    let pf86 = std::env::var("ProgramFiles(x86)").unwrap_or_else(|_| r"C:\Program Files (x86)".into());
    let local = std::env::var("LOCALAPPDATA").unwrap_or_default();
    let pf = PathBuf::from(pf);
    let pf86 = PathBuf::from(pf86);
    let local = PathBuf::from(local);
    let user_home = dirs::home_dir().unwrap_or_default();

    let vendor_bases = [
        pf.join("Java"),
        pf.join("Eclipse Adoptium"),
        pf.join("Eclipse Foundation"),
        pf.join("AdoptOpenJDK"),
        pf.join("Microsoft"),
        pf.join("Zulu"),
        pf.join("BellSoft"),
        pf.join("Amazon Corretto"),
        pf.join("Temurin"),
        pf.join("OpenJDK"),
        pf.join("Semeru"),
        pf.join("JetBrains"),
        pf86.join("Java"),
        local.join("Programs").join("Eclipse Adoptium"),
        local.join("Programs").join("Java"),
        local.join("Programs").join("Microsoft"),
        user_home.join(".jdks"),
        user_home.join(".gradle").join("jdks"),
        user_home.join(".minecraft").join("runtime"),
    ];
    for base in &vendor_bases {
        scan_vendor_dir(&mut dirs, base);
    }
    // 常见单层结构：Microsoft\jdk-17.0.x、Java\jdk-21 直接是目录
    for base in [pf.join("Microsoft"), pf.join("Java"), pf.join("JetBrains")] {
        push_candidate(&mut dirs, base);
    }
    for d in dirs {
        push_candidate(&mut candidates, d);
    }

    let mut seen: HashSet<String> = HashSet::new();
    let mut found: Vec<JavaInfo> = Vec::new();
    for c in candidates {
        let Some(exe) = java_exe_in(&c) else { continue };
        let key = std::fs::canonicalize(&exe)
            .unwrap_or_else(|_| exe.clone())
            .to_string_lossy()
            .to_lowercase();
        if !seen.insert(key) {
            continue;
        }
        if let Some(mut info) = inspect_java(&exe) {
            info.is_user_added = extra_set.contains(&info.path.to_lowercase());
            found.push(info);
        }
    }
    found.sort_by(|a, b| {
        b.major
            .cmp(&a.major)
            .then_with(|| a.path.len().cmp(&b.path.len()))
            .then_with(|| a.path.cmp(&b.path))
    });
    found
}

/// 根据版本要求的 Java 主版本挑选运行时；手动指定的路径优先。
pub fn pick_java(javas: &[JavaInfo], required_major: Option<u32>, configured: &str) -> Option<JavaInfo> {
    let configured = normalize_path(configured);
    if !configured.is_empty() {
        if let Some(info) = inspect_java(Path::new(&configured)) {
            return Some(info);
        }
    }
    let Some(required) = required_major.filter(|m| *m > 0) else {
        return javas.first().cloned();
    };
    if let Some(exact) = javas.iter().find(|j| j.major == required) {
        return Some(exact.clone());
    }
    if let Some(newer) = javas
        .iter()
        .filter(|j| j.major >= required)
        .min_by_key(|j| j.major)
    {
        return Some(newer.clone());
    }
    javas.first().cloned()
}

/// 判断某个 Java 主版本是否适合该游戏版本：旧版本仅兼容 Java 8，较新版本接受所需主版本或更高版本。
pub fn is_suitable_for(java: &JavaInfo, required_major: Option<u32>) -> bool {
    match required_major.filter(|m| *m > 0) {
        None => true,
        Some(req) if req <= 8 => java.major == 8,
        Some(req) => java.major >= req,
    }
}

/// 选择 Mojang 官方 Java 运行时中能满足要求的最小主版本。
pub fn mojang_download_major(required_major: u32) -> Option<u32> {
    MOJANG_JAVA_RUNTIMES
        .iter()
        .map(|(v, _)| *v)
        .filter(|v| *v >= required_major)
        .min()
}

pub const MOJANG_JAVA_MANIFEST_URL: &str =
    "https://launchermeta.mojang.com/v1/products/java-runtime/2ec0cc96c44e5a76b9c8b7c39df7210883d12871/all.json";

const MOJANG_JAVA_RUNTIMES: &[(u32, &str)] = &[
    (8, "jre-legacy"),
    (16, "java-runtime-alpha"),
    (17, "java-runtime-gamma"),
    (21, "java-runtime-delta"),
    (25, "java-runtime-epsilon"),
];

/// 当前平台在 Mojang Java 运行时清单中的平台键。
pub fn mojang_java_platform() -> Option<&'static str> {
    Some(match (std::env::consts::OS, std::env::consts::ARCH) {
        ("windows", "x86_64") => "windows-x64",
        ("windows", "aarch64") => "windows-arm64",
        ("windows", "x86") => "windows-x86",
        ("macos", "aarch64") => "mac-os-arm64",
        ("macos", "x86_64") => "mac-os",
        ("linux", "x86_64") => "linux",
        ("linux", "x86") => "linux-i386",
        _ => return None,
    })
}

pub fn mojang_java_runtime_for(version: u32) -> Option<&'static str> {
    MOJANG_JAVA_RUNTIMES
        .iter()
        .find(|(v, _)| *v == version)
        .map(|(_, runtime)| *runtime)
}

pub fn mojang_java_manifest_url(
    manifest: &serde_json::Value,
    platform: &str,
    runtime: &str,
) -> Option<String> {
    manifest
        .get(platform)?
        .get(runtime)?
        .as_array()?
        .first()?
        .get("manifest")?
        .get("url")?
        .as_str()
        .filter(|url| !url.is_empty())
        .map(|url| url.to_string())
}

pub fn mojang_java_versions_from_manifest(
    manifest: &serde_json::Value,
    platform: &str,
) -> Vec<String> {
    MOJANG_JAVA_RUNTIMES
        .iter()
        .filter(|(_, runtime)| mojang_java_manifest_url(manifest, platform, runtime).is_some())
        .map(|(version, _)| version.to_string())
        .collect()
}

/// 在解压后的 Java 运行时目录里寻找可执行文件。
pub fn find_java_exe(dir: &Path) -> Option<PathBuf> {
    let bin = dir.join("bin");
    for name in ["javaw.exe", "java.exe", "java"] {
        let p = bin.join(name);
        if p.is_file() {
            return Some(p);
        }
    }
    fn walk(dir: &Path, depth: u32) -> Option<PathBuf> {
        if depth == 0 {
            return None;
        }
        let entries = std::fs::read_dir(dir).ok()?;
        let mut dirs = Vec::new();
        for entry in entries.flatten() {
            let p = entry.path();
            if p.is_file() {
                let name = p.file_name().and_then(|n| n.to_str()).unwrap_or("");
                if matches!(name, "javaw.exe" | "java.exe" | "java") {
                    return Some(p);
                }
            } else if p.is_dir() {
                dirs.push(p);
            }
        }
        for d in dirs {
            if let Some(found) = walk(&d, depth - 1) {
                return Some(found);
            }
        }
        None
    }
    walk(dir, 3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_java_major_versions() {
        assert_eq!(parse_major("1.8.0_411"), 8);
        assert_eq!(parse_major("17.0.9"), 17);
        assert_eq!(parse_major("21"), 21);
        assert_eq!(parse_major("21-ea"), 21);
        assert_eq!(parse_major("java version \"1.7.0_80\""), 7);
        assert_eq!(parse_major("11.0.24+8-LTS"), 11);
    }

    #[test]
    fn parses_java_version_output() {
        let out = "openjdk version \"21.0.2\" 2024-01-16 LTS\nOpenJDK Runtime Environment Temurin-21.0.2+13";
        assert_eq!(parse_version_output(out).as_deref(), Some("21.0.2"));
    }

    #[test]
    fn picks_matching_java() {
        let javas = vec![
            JavaInfo { path: "a".into(), version: "21.0.2".into(), major: 21, ..Default::default() },
            JavaInfo { path: "b".into(), version: "17.0.9".into(), major: 17, ..Default::default() },
            JavaInfo { path: "c".into(), version: "1.8.0_411".into(), major: 8, ..Default::default() },
        ];
        assert_eq!(pick_java(&javas, Some(17), "").unwrap().path, "b");
        assert_eq!(pick_java(&javas, Some(16), "").unwrap().path, "b");
        assert_eq!(pick_java(&javas, Some(8), "").unwrap().path, "c");
        assert_eq!(pick_java(&javas, None, "").unwrap().path, "a");
    }
}
