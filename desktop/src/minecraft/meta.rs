//! Minecraft 版本元数据：版本清单、版本 JSON、规则判定、参数模板与库路径解析。

use serde::{Deserialize, Serialize};
use std::collections::HashMap;

pub const OFFICIAL_MANIFEST_URL: &str =
    "https://piston-meta.mojang.com/mc/game/version_manifest_v2.json";
pub const BMCLAPI_MANIFEST_URL: &str =
    "https://bmclapi2.bangbang93.com/mc/game/version_manifest_v2.json";
pub const DEFAULT_LIBRARY_BASE: &str = "https://libraries.minecraft.net/";
pub const RESOURCES_BASE: &str = "https://resources.download.minecraft.net";

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LatestVersions {
    pub release: String,
    pub snapshot: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct ManifestVersion {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    pub url: String,
    pub time: String,
    #[serde(rename = "releaseTime")]
    pub release_time: String,
    pub sha1: String,
    #[serde(rename = "complianceLevel")]
    pub compliance_level: Option<i32>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct VersionManifest {
    pub latest: LatestVersions,
    pub versions: Vec<ManifestVersion>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AssetIndexRef {
    pub id: String,
    pub sha1: String,
    pub size: u64,
    #[serde(rename = "totalSize")]
    pub total_size: u64,
    pub url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct DownloadArtifact {
    pub path: Option<String>,
    pub sha1: Option<String>,
    pub size: Option<u64>,
    pub url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct VersionDownloads {
    pub client: Option<DownloadArtifact>,
    pub server: Option<DownloadArtifact>,
    #[serde(rename = "client_mappings")]
    pub client_mappings: Option<DownloadArtifact>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct JavaVersion {
    pub component: String,
    #[serde(rename = "majorVersion")]
    pub major_version: u32,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct OsRule {
    pub name: Option<String>,
    pub version: Option<String>,
    pub arch: Option<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Rule {
    pub action: String,
    pub os: Option<OsRule>,
    pub features: Option<HashMap<String, bool>>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LibraryDownloads {
    pub artifact: Option<DownloadArtifact>,
    pub classifiers: Option<HashMap<String, DownloadArtifact>>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Extract {
    pub exclude: Vec<String>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Library {
    pub name: String,
    pub downloads: Option<LibraryDownloads>,
    pub natives: Option<HashMap<String, String>>,
    pub rules: Option<Vec<Rule>>,
    pub extract: Option<Extract>,
    pub url: Option<String>,
    pub sha1: Option<String>,
    pub size: Option<u64>,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ArgValue {
    One(String),
    Many(Vec<String>),
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(untagged)]
pub enum ArgEntry {
    Plain(String),
    Rule {
        #[serde(default)]
        rules: Option<Vec<Rule>>,
        value: ArgValue,
    },
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Arguments {
    pub game: Vec<ArgEntry>,
    pub jvm: Vec<ArgEntry>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LoggingFile {
    pub id: String,
    pub sha1: String,
    pub size: u64,
    pub url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct LoggingClient {
    pub argument: String,
    pub file: Option<LoggingFile>,
    #[serde(rename = "type")]
    pub kind: String,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct Logging {
    pub client: Option<LoggingClient>,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct VersionJson {
    pub id: String,
    #[serde(rename = "type")]
    pub kind: String,
    #[serde(rename = "mainClass")]
    pub main_class: String,
    #[serde(rename = "inheritsFrom")]
    pub inherits_from: Option<String>,
    pub assets: String,
    #[serde(rename = "assetIndex")]
    pub asset_index: Option<AssetIndexRef>,
    pub downloads: Option<VersionDownloads>,
    #[serde(rename = "javaVersion")]
    pub java_version: Option<JavaVersion>,
    pub libraries: Vec<Library>,
    pub arguments: Option<Arguments>,
    #[serde(rename = "minecraftArguments")]
    pub minecraft_arguments: Option<String>,
    pub logging: Option<Logging>,
    #[serde(rename = "complianceLevel")]
    pub compliance_level: Option<i32>,
    #[serde(rename = "releaseTime")]
    pub release_time: Option<String>,
    pub time: Option<String>,
    #[serde(rename = "minimumLauncherVersion")]
    pub minimum_launcher_version: Option<i32>,
}

#[derive(Clone, Debug, Default)]
pub struct RuleContext {
    pub os: String,
    pub os_version: String,
    pub arch: String,
    pub features: HashMap<String, bool>,
}

impl RuleContext {
    pub fn windows(features: HashMap<String, bool>) -> Self {
        Self {
            os: "windows".to_string(),
            os_version: "10.0".to_string(),
            arch: if cfg!(target_pointer_width = "64") { "x64".into() } else { "x86".into() },
            features,
        }
    }
}

fn os_matches(rule: &OsRule, ctx: &RuleContext) -> bool {
    if let Some(name) = &rule.name {
        if !name.eq_ignore_ascii_case(&ctx.os) {
            return false;
        }
    }
    if let Some(arch) = &rule.arch {
        let arch_ok = match arch.as_str() {
            "x86" => ctx.arch == "x86",
            "x64" | "amd64" => ctx.arch == "x64",
            "arm64" | "aarch64" => ctx.arch == "arm64",
            other => other.eq_ignore_ascii_case(&ctx.arch),
        };
        if !arch_ok {
            return false;
        }
    }
    if let Some(version) = &rule.version {
        let ok = regex::Regex::new(version)
            .map(|re| re.is_match(&ctx.os_version))
            .unwrap_or(false);
        if !ok {
            return false;
        }
    }
    true
}

fn features_match(features: &HashMap<String, bool>, ctx: &RuleContext) -> bool {
    for (k, v) in features {
        let actual = ctx.features.get(k).copied().unwrap_or(false);
        if actual != *v {
            return false;
        }
    }
    true
}

/// 按 Mojang 规则判定是否允许；无规则默认允许，命中最后一条规则决定结果。
pub fn rules_allow(rules: Option<&Vec<Rule>>, ctx: &RuleContext) -> bool {
    let Some(rules) = rules else { return true };
    if rules.is_empty() {
        return true;
    }
    let mut allowed = false;
    for rule in rules {
        let os_ok = rule.os.as_ref().map(|o| os_matches(o, ctx)).unwrap_or(true);
        let feat_ok = rule
            .features
            .as_ref()
            .map(|f| features_match(f, ctx))
            .unwrap_or(true);
        if os_ok && feat_ok {
            allowed = rule.action == "allow";
        }
    }
    allowed
}

/// 解析 Maven 坐标 `group:artifact:version[:classifier][@ext]` 为仓库相对路径。
pub fn maven_path(name: &str) -> Option<String> {
    let name = name.trim();
    let (coords, ext) = match name.split_once('@') {
        Some((a, b)) => (a, b),
        None => (name, "jar"),
    };
    let parts: Vec<&str> = coords.split(':').collect();
    if parts.len() < 3 {
        return None;
    }
    let group = parts[0];
    let artifact = parts[1];
    let version = parts[2];
    let classifier = parts.get(3).copied().filter(|c| !c.is_empty());
    let file = match classifier {
        Some(c) => format!("{artifact}-{version}-{c}.{ext}"),
        None => format!("{artifact}-{version}.{ext}"),
    };
    Some(format!(
        "{}/{}/{}/{file}",
        group.replace('.', "/"),
        artifact,
        version
    ))
}

/// 库 artifact 的仓库相对路径（优先使用 `downloads.artifact.path`）。
pub fn library_path(lib: &Library) -> Option<String> {
    if let Some(artifact) = lib.downloads.as_ref().and_then(|d| d.artifact.as_ref()) {
        if let Some(p) = &artifact.path {
            if !p.trim().is_empty() {
                return Some(p.clone());
            }
        }
    }
    maven_path(&lib.name)
}

/// 库 artifact 的下载地址。
pub fn library_url(lib: &Library) -> Option<String> {
    if let Some(artifact) = lib.downloads.as_ref().and_then(|d| d.artifact.as_ref()) {
        if !artifact.url.trim().is_empty() {
            return Some(artifact.url.clone());
        }
    }
    let path = maven_path(&lib.name)?;
    let base = lib
        .url
        .as_deref()
        .filter(|u| !u.trim().is_empty())
        .unwrap_or(DEFAULT_LIBRARY_BASE)
        .trim_end_matches('/');
    Some(format!("{base}/{path}"))
}

/// 旧版（<=1.12）natives 分类器对应的 jar（`natives` 映射 + `downloads.classifiers`）。
pub fn natives_artifact(lib: &Library, ctx: &RuleContext) -> Option<(String, DownloadArtifact)> {
    let natives = lib.natives.as_ref()?;
    let template = natives.get(&ctx.os)?;
    let classifier = template.replace("${arch}", if ctx.arch == "x86" { "32" } else { "64" });
    let downloads = lib.downloads.as_ref()?;
    let artifact = downloads.classifiers.as_ref()?.get(&classifier)?.clone();
    let path = artifact.path.clone().or_else(|| {
        let name = format!("{}:{}", lib.name, classifier);
        maven_path(&name)
    })?;
    Some((path, artifact))
}

/// 合并 `inheritsFrom` 父子版本 JSON（子版本覆盖主类等字段，库与参数按父→子拼接）。
pub fn merge_version_json(parent: &VersionJson, child: &VersionJson) -> VersionJson {
    let mut merged = child.clone();
    if merged.main_class.is_empty() {
        merged.main_class = parent.main_class.clone();
    }
    if merged.assets.is_empty() {
        merged.assets = parent.assets.clone();
    }
    if merged.asset_index.is_none() {
        merged.asset_index = parent.asset_index.clone();
    }
    if merged.downloads.is_none() {
        merged.downloads = parent.downloads.clone();
    }
    if merged.java_version.is_none() {
        merged.java_version = parent.java_version.clone();
    }
    if merged.logging.is_none() {
        merged.logging = parent.logging.clone();
    }
    if merged.kind.is_empty() {
        merged.kind = parent.kind.clone();
    }
    if merged.release_time.is_none() {
        merged.release_time = parent.release_time.clone();
    }
    if merged.time.is_none() {
        merged.time = parent.time.clone();
    }
    if merged.minecraft_arguments.is_none() {
        merged.minecraft_arguments = parent.minecraft_arguments.clone();
    }
    merged.inherits_from = None;

    let mut libraries = parent.libraries.clone();
    libraries.extend(child.libraries.clone());
    merged.libraries = libraries;

    match (&parent.arguments, &child.arguments) {
        (Some(p), Some(c)) => {
            let mut game = p.game.clone();
            game.extend(c.game.clone());
            let mut jvm = p.jvm.clone();
            jvm.extend(c.jvm.clone());
            merged.arguments = Some(Arguments { game, jvm });
        }
        (Some(p), None) => merged.arguments = Some(p.clone()),
        (None, Some(c)) => merged.arguments = Some(c.clone()),
        (None, None) => merged.arguments = None,
    }
    merged.compliance_level = match (parent.compliance_level, child.compliance_level) {
        (Some(a), Some(b)) => Some(a.max(b)),
        (a, b) => a.or(b),
    };
    merged
}

/// 替换 `${...}` 占位符。
pub fn substitute(template: &str, vars: &HashMap<&str, String>) -> String {
    let mut out = String::with_capacity(template.len());
    let bytes = template.as_bytes();
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'$' && i + 1 < bytes.len() && bytes[i + 1] == b'{' {
            if let Some(rel_end) = template[i + 2..].find('}') {
                let key = &template[i + 2..i + 2 + rel_end];
                if let Some(val) = vars.get(key) {
                    out.push_str(val);
                    i = i + 2 + rel_end + 1;
                    continue;
                }
            }
        }
        let ch = template[i..].chars().next().unwrap();
        out.push(ch);
        i += ch.len_utf8();
    }
    out
}

/// 展开参数条目（含规则判定与占位符替换）。
pub fn evaluate_arguments(
    entries: &[ArgEntry],
    ctx: &RuleContext,
    vars: &HashMap<&str, String>,
) -> Vec<String> {
    let mut out = Vec::new();
    for entry in entries {
        match entry {
            ArgEntry::Plain(s) => out.push(substitute(s, vars)),
            ArgEntry::Rule { rules, value } => {
                if rules_allow(rules.as_ref(), ctx) {
                    match value {
                        ArgValue::One(s) => out.push(substitute(s, vars)),
                        ArgValue::Many(list) => {
                            for s in list {
                                out.push(substitute(s, vars));
                            }
                        }
                    }
                }
            }
        }
    }
    out
}

/// 旧版 `minecraftArguments` 字符串按空白切分后替换占位符。
pub fn legacy_game_arguments(raw: &str, vars: &HashMap<&str, String>) -> Vec<String> {
    raw.split_whitespace().map(|s| substitute(s, vars)).collect()
}

pub fn java_major_for(version: &VersionJson) -> Option<u32> {
    version.java_version.as_ref().map(|j| j.major_version).filter(|m| *m > 0)
}

/// 资源索引（assets/indexes/<id>.json）。
#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AssetObject {
    pub hash: String,
    pub size: u64,
}

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct AssetsIndex {
    pub objects: HashMap<String, AssetObject>,
    #[serde(default, rename = "virtual")]
    pub virtual_: bool,
    #[serde(rename = "map_to_resources")]
    pub map_to_resources: bool,
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ctx() -> RuleContext {
        RuleContext::windows(HashMap::new())
    }

    #[test]
    fn maven_paths_and_urls() {
        assert_eq!(
            maven_path("org.lwjgl:lwjgl:3.3.3").as_deref(),
            Some("org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3.jar")
        );
        assert_eq!(
            maven_path("net.fabricmc:fabric-loader:0.16.9").as_deref(),
            Some("net/fabricmc/fabric-loader/0.16.9/fabric-loader-0.16.9.jar")
        );
        assert_eq!(
            maven_path("org.lwjgl:lwjgl:3.3.3:natives-windows").as_deref(),
            Some("org/lwjgl/lwjgl/3.3.3/lwjgl-3.3.3-natives-windows.jar")
        );
        let lib = Library {
            name: "net.fabricmc:fabric-loader:0.16.9".into(),
            url: Some("https://maven.fabricmc.net/".into()),
            ..Default::default()
        };
        assert_eq!(
            library_url(&lib).as_deref(),
            Some("https://maven.fabricmc.net/net/fabricmc/fabric-loader/0.16.9/fabric-loader-0.16.9.jar")
        );
    }

    #[test]
    fn rules_match_os_and_features() {
        let allow_win = Rule {
            action: "allow".into(),
            os: Some(OsRule { name: Some("windows".into()), ..Default::default() }),
            features: None,
        };
        let disallow_osx = Rule {
            action: "disallow".into(),
            os: Some(OsRule { name: Some("osx".into()), ..Default::default() }),
            features: None,
        };
        assert!(rules_allow(Some(&vec![allow_win.clone(), disallow_osx.clone()]), &ctx()));
        let linux_only = vec![Rule {
            action: "allow".into(),
            os: Some(OsRule { name: Some("linux".into()), ..Default::default() }),
            features: None,
        }];
        assert!(!rules_allow(Some(&linux_only), &ctx()));

        let feature_rule = vec![Rule {
            action: "allow".into(),
            os: None,
            features: Some(HashMap::from([("has_custom_resolution".to_string(), true)])),
        }];
        assert!(!rules_allow(Some(&feature_rule), &ctx()));
        let mut with_res = ctx();
        with_res.features.insert("has_custom_resolution".into(), true);
        assert!(rules_allow(Some(&feature_rule), &with_res));
    }

    #[test]
    fn substitutes_placeholders_and_evaluates_arguments() {
        let vars = HashMap::from([
            ("auth_player_name", "Steve".to_string()),
            ("version_name", "1.21.4".to_string()),
        ]);
        assert_eq!(
            substitute("--username ${auth_player_name} --version ${version_name} --x ${unknown}", &vars),
            "--username Steve --version 1.21.4 --x ${unknown}"
        );
        let entries = vec![
            ArgEntry::Plain("--username".into()),
            ArgEntry::Plain("${auth_player_name}".into()),
            ArgEntry::Rule {
                rules: Some(vec![Rule {
                    action: "allow".into(),
                    os: None,
                    features: Some(HashMap::from([("is_demo_user".to_string(), true)])),
                }]),
                value: ArgValue::One("--demo".into()),
            },
        ];
        let out = evaluate_arguments(&entries, &ctx(), &vars);
        assert_eq!(out, vec!["--username", "Steve"]);
    }

    #[test]
    fn merges_child_version_with_parent() {
        let parent: VersionJson = serde_json::from_str(r#"{
            "id":"1.21.4","type":"release","mainClass":"net.minecraft.client.main.Main",
            "assets":"17","assetIndex":{"id":"17","sha1":"a","size":1,"totalSize":1,"url":"https://x"},
            "downloads":{"client":{"sha1":"b","size":10,"url":"https://y"}},
            "javaVersion":{"component":"java-runtime-delta","majorVersion":21},
            "libraries":[{"name":"org.lwjgl:lwjgl:3.3.3"}],
            "arguments":{"game":["--version","${version_name}"],"jvm":["-cp","${classpath}"]}
        }"#).unwrap();
        let child: VersionJson = serde_json::from_str(r#"{
            "id":"fabric-loader-0.16.9-1.21.4","inheritsFrom":"1.21.4",
            "mainClass":"net.fabricmc.loader.impl.launch.knot.KnotClient",
            "libraries":[{"name":"net.fabricmc:fabric-loader:0.16.9","url":"https://maven.fabricmc.net/"}]
        }"#).unwrap();
        let merged = merge_version_json(&parent, &child);
        assert_eq!(merged.id, "fabric-loader-0.16.9-1.21.4");
        assert_eq!(merged.main_class, "net.fabricmc.loader.impl.launch.knot.KnotClient");
        assert_eq!(merged.java_version.unwrap().major_version, 21);
        assert_eq!(merged.libraries.len(), 2);
        assert!(merged.inherits_from.is_none());
        assert_eq!(merged.arguments.unwrap().game.len(), 2);
    }
}
