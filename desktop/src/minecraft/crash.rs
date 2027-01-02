//! Minecraft 启动失败 / 崩溃分析：按 PCL2 的报错规则匹配日志并生成错误报告。

use std::fs;
use std::io::Write;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use super::config::{self, McConfig};
use super::launch::LaunchState;

#[derive(Clone, Debug, Serialize, Deserialize, Default)]
#[serde(default)]
pub struct CrashReport {
    pub title: String,
    pub message: String,
    pub detail: String,
    pub log_path: String,
    pub log_tail: Vec<String>,
    pub version: String,
    pub exit_code: Option<i32>,
}

const FOOTER_VIEW: &str = "你可以查看错误报告了解错误具体是如何发生的。";
const FOOTER_HELP: &str = "如果要寻求帮助，请把错误报告文件发给对方，而不是发送这个窗口的照片或者截图。";

fn with_footer(text: String, crash: bool) -> String {
    if !crash {
        return text;
    }
    format!("{text}\n\n{FOOTER_VIEW}\n{FOOTER_HELP}")
}

fn read_limited(path: &Path, max: u64) -> Option<String> {
    let meta = fs::metadata(path).ok()?;
    if !meta.is_file() || meta.len() == 0 {
        return None;
    }
    let data = fs::read(path).ok()?;
    let start = data.len().saturating_sub(max as usize);
    Some(String::from_utf8_lossy(&data[start..]).to_string())
}

fn newest_in_dir(dir: &Path, predicate: impl Fn(&Path) -> bool) -> Option<PathBuf> {
    let entries = fs::read_dir(dir).ok()?;
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        if !path.is_file() || !predicate(&path) {
            continue;
        }
        let modified = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .unwrap_or(std::time::UNIX_EPOCH);
        if best.as_ref().map(|(t, _)| modified > *t).unwrap_or(true) {
            best = Some((modified, path));
        }
    }
    best.map(|(_, p)| p)
}

fn find_hs_err(game_dir: &Path) -> Option<PathBuf> {
    let entries = fs::read_dir(game_dir).ok()?;
    let mut best: Option<(std::time::SystemTime, PathBuf)> = None;
    for entry in entries.flatten() {
        let path = entry.path();
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("");
        if !name.starts_with("hs_err_pid") || !name.ends_with(".log") || !path.is_file() {
            continue;
        }
        let modified = entry
            .metadata()
            .ok()
            .and_then(|m| m.modified().ok())
            .unwrap_or(std::time::UNIX_EPOCH);
        if best.as_ref().map(|(t, _)| modified > *t).unwrap_or(true) {
            best = Some((modified, path));
        }
    }
    best.map(|(_, p)| p)
}

fn tail_lines(text: &str, count: usize) -> Vec<String> {
    let lines: Vec<&str> = text.lines().collect();
    let start = lines.len().saturating_sub(count);
    lines[start..].iter().map(|s| s.to_string()).collect()
}

fn line_value(text: &str, marker: &str) -> Option<String> {
    for line in text.lines() {
        if let Some(pos) = line.find(marker) {
            let value = line[pos + marker.len()..].trim();
            if !value.is_empty() {
                return Some(value.to_string());
            }
        }
    }
    None
}

fn jar_name(value: &str) -> String {
    let trimmed = value.trim().trim_matches(|c| c == '"' || c == '\'' || c == '[' || c == ']');
    trimmed
        .rsplit(['/', '\\'])
        .next()
        .unwrap_or(trimmed)
        .to_string()
}

fn fabric_solution(log: &str) -> Option<String> {
    let mut lines = log.lines();
    while let Some(line) = lines.next() {
        if line.contains("A potential solution has been determined:")
            || line.contains("确定了一种可能的解决方法")
        {
            let mut out = Vec::new();
            for next in lines.by_ref() {
                let trimmed = next.trim();
                if trimmed.starts_with("- ") || trimmed.starts_with("• ") {
                    out.push(trimmed.trim_start_matches(['-', '•', ' ']).trim().to_string());
                } else if !trimmed.is_empty() && !out.is_empty() {
                    break;
                }
            }
            if !out.is_empty() {
                return Some(out.join("\n"));
            }
        }
    }
    None
}

fn missing_dependencies(log: &str) -> Vec<String> {
    let mut deps = Vec::new();
    for line in log.lines() {
        let lower = line.to_ascii_lowercase();
        let needs = lower.contains("requires")
            || lower.contains("depends on")
            || lower.contains("missing")
            || line.contains("需要")
            || line.contains("缺少");
        let about_mod = line.contains("模组") || lower.contains("mod") || lower.contains("fabric") || lower.contains("quilt");
        if needs && about_mod {
            let text = line.trim();
            if !text.is_empty()
                && !text.starts_with("HARD_DEP")
                && !text.contains("Immediate reason:")
                && !text.contains("Reason:")
                && !deps.iter().any(|d| d == text)
            {
                deps.push(text.to_string());
            }
            if deps.len() >= 8 {
                break;
            }
        }
    }
    deps
}

fn analyze_reasons(
    log_mc: &str,
    log_crash: &str,
    log_hs: &str,
    log_all: &str,
) -> (Vec<String>, Vec<String>) {
    let mut reasons: Vec<String> = Vec::new();
    let detail: Vec<String> = Vec::new();
    let add = |reasons: &mut Vec<String>, msg: String| {
        if !msg.trim().is_empty() && !reasons.contains(&msg) {
            reasons.push(msg);
        }
    };

    if log_all.contains("Unrecognized option:") {
        add(&mut reasons, "由于 Java 参数有误，导致游戏无法继续运行。\n请检查高级选项中的 Java 虚拟机参数和游戏参数设置是否有误。".into());
    }
    if log_all.contains("The directories below appear to be extracted jar files")
        || log_all.contains("Extracted mod jars found, loading will NOT continue")
    {
        add(&mut reasons, "由于 Mod 文件被解压了，导致游戏无法继续运行。\n直接把整个 Mod 文件放进 Mod 文件夹中即可，若解压就会导致游戏出错。\n\n请删除 Mod 文件夹中已被解压的 Mod，然后再启动游戏。".into());
    }
    if log_all.contains("java.lang.OutOfMemoryError")
        || log_all.contains("an out of memory error")
        || log_all.contains("Out of Memory Error")
        || log_all.contains("The system is out of physical RAM or swap space")
    {
        if log_all.contains("OpenJ9") {
            add(&mut reasons, "游戏因为使用 OpenJ9 而崩溃了。\n请在版本设置的 Java 选项中改用非 OpenJ9 的 Java，然后再启动游戏。".into());
        }
        add(&mut reasons, "Minecraft 内存不足，导致其无法继续运行。\n这很可能是因为电脑内存不足、游戏分配的内存不足，或是配置要求过高。\n\n你可以尝试在 更多 → 百宝箱 中选择 内存优化，然后再启动游戏。\n如果还是不行，请在启动设置中增加为游戏分配的内存，并删除配置要求较高的材质、Mod、光影。\n如果依然不奏效，请在开始游戏前尽量关闭其他软件，或者……换台电脑？".into());
    }
    if log_all.contains("Unable to make protected final java.lang.Class")
        || log_all.contains("java.lang.NoSuchFieldException: ucp")
        || log_all.contains("because module java.base does not export")
        || log_all.contains("jdk.nashorn.api.scripting.NashornScriptEngineFactory")
        || log_all.contains("java.lang.invoke.LambdaMetafactory")
    {
        add(&mut reasons, "游戏似乎因为你所使用的 Java 版本过高而崩溃了。\n请在版本设置的 Java 选项中改用较低版本的 Java，然后再启动游戏。\n如果没有，可以从网络中下载、安装一个。".into());
    }
    if log_all.contains("Unsupported class file major version")
        || log_all.contains("Unsupported major.minor version")
        || log_all.contains("Level is not supported by the active JRE or ASM version")
    {
        add(&mut reasons, "游戏不兼容你当前使用的 Java。\n请在版本设置的 Java 选项中改用合适版本的 Java，然后再启动游戏。\n如果你没有安装任何 Mod 并且因此崩溃，请向 NexBox 提交反馈。".into());
    }
    if log_all.contains("Invalid module name: '' is not a Java identifier") {
        add(&mut reasons, "由于有 Mod 的名称包含特殊字符，导致游戏崩溃。\n请尝试修改 Mod 文件名，让它只包含英文字母、数字、减号（-）、下划线（_）和小数点，然后再启动游戏。".into());
    }
    if log_all.contains("Invalid maximum heap size") {
        add(&mut reasons, "你似乎正在使用 32 位 Java，这会导致 Minecraft 无法使用所需的内存，进而造成崩溃。\n\n请在启动设置的 Java 选择一项中改用 64 位的 Java 再启动游戏，然后再启动游戏。\n如果你没有安装 64 位的 Java，你可以从网络中下载、安装一个。".into());
    }
    if log_all.contains("Couldn't set pixel format")
        || log_all.contains("Pixel format not accelerated")
        || log_hs.contains("# C  [ig")
        || log_hs.contains("# C  [atio")
        || log_hs.contains("# C  [nvoglv")
    {
        add(&mut reasons, "你的显卡驱动存在问题，或未使用独立显卡，导致游戏无法正常运行。\n\n如果你的电脑存在独立显卡，请使用独立显卡而非核显启动 NexBox 与 Minecraft。\n如果问题依然存在，请尝试升级你的显卡驱动到最新版本，或回退到出厂版本。\n如果还是不行，还可以尝试使用 8.0.51 或更低版本的 Java。".into());
    }
    if log_all.contains("1282: Invalid operation") {
        add(&mut reasons, "你所使用的光影或材质导致游戏出现了一些问题……\n\n请尝试删除你所添加的这些额外资源。".into());
    }
    if log_all.contains("Shaders Mod detected. Please remove it, OptiFine has built-in support for shaders.") {
        add(&mut reasons, "无需同时安装 OptiFine 和 Shaders Mod，OptiFine 已经集成了 Shaders Mod 的功能。\n在删除 Shaders Mod 后，游戏即可正常运行。".into());
    }
    if log_all.contains("NoSuchMethodError: sun.security.util.ManifestEntryVerifier") {
        add(&mut reasons, "由于低版本 Forge 与当前 Java 不兼容，导致了游戏崩溃。\n\n请尝试以下解决方案：\n - 更新 Forge 到 36.2.26 或更高版本\n - 换用版本低于 1.8.0.320 的 Java".into());
    }
    if log_all.contains("ParsingException: Not enough data available") {
        add(&mut reasons, "由于 Night Config 存在问题，导致了游戏崩溃。\n你可以尝试安装 Night Config Fixes 模组，这或许能解决此问题。".into());
    }
    if log_all.contains("has been compiled by a more recent version of the Java Runtime")
        || log_all.contains("no such method: sun.misc.Unsafe.defineAnonymousClass")
        || log_all.contains("The requested compatibility level JAVA_11 could not be set")
    {
        add(&mut reasons, "你所安装的部分 Mod 似乎需要使用 Java 11 启动。\n请在启动设置的 Java 选择一项中改用 Java 11，然后再启动游戏。\n如果你没有安装 Java 11，你可以从网络中下载、安装一个。".into());
    }
    if log_all.contains("signer information does not match signer information of other classes in the same package") {
        add(&mut reasons, "部分文件或内容校验失败，导致游戏出现了问题。\n\n请尝试删除游戏（包括 Mod）并重新下载，或尝试在重新下载时使用 VPN。".into());
    }
    if log_all.contains("maximum id range exceeded") {
        add(&mut reasons, "你所安装的 Mod 过多，超出了游戏的 ID 限制，导致了游戏崩溃。\n请尝试安装 JEID 等修复 Mod，或删除部分大型 Mod。".into());
    }
    if log_all.contains("Manually triggered debug crash") {
        add(&mut reasons, "* 事实上，你的游戏没有任何问题，这是你自己触发的崩溃。\n* 你难道没有更重要的事要做吗？".into());
    }
    if log_all.contains("OptiFine") && log_all.contains("has mods that were not found") {
        add(&mut reasons, "由于 OptiFine 与当前版本的 Forge 不兼容，导致了游戏崩溃。\n\n请前往 OptiFine 官网（https://optifine.net/downloads）查看 OptiFine 所兼容的 Forge 版本，并严格按照对应版本重新安装游戏。".into());
    }

    if let Some(sol) = fabric_solution(log_mc).or_else(|| fabric_solution(log_crash)).or_else(|| fabric_solution(log_all)) {
        add(&mut reasons, format!("Fabric 提供了以下解决方案：\n{sol}\n\n请根据上述信息进行对应处理，如果看不懂英文可以使用翻译软件。"));
    }

    if log_all.contains("DuplicateModsFoundException")
        || log_all.contains("Found a duplicate mod")
        || log_all.contains("Found duplicate mods")
        || log_all.contains("ModResolutionException: Duplicate")
    {
        let mut names: Vec<String> = Vec::new();
        for line in log_all.lines() {
            if line.contains("Found a duplicate mod") || line.contains("Found duplicate mods") || line.contains("ModResolutionException: Duplicate") {
                if let Some(jar) = line.split_whitespace().find(|w| w.to_ascii_lowercase().ends_with(".jar")) {
                    let name = jar_name(jar);
                    if !name.is_empty() && !names.contains(&name) {
                        names.push(name);
                    }
                }
            }
            if line.contains("Mod ID: '") {
                if let Some(rest) = line.split("Mod ID: '").nth(1) {
                    if let Some(id) = rest.split('\'').next() {
                        let id = id.trim();
                        if !id.is_empty() && !names.contains(&id.to_string()) {
                            names.push(id.to_string());
                        }
                    }
                }
            }
            if names.len() >= 8 {
                break;
            }
        }
        let msg = if names.is_empty() {
            "你可能重复安装了多个相同的 Mod，导致游戏出错。\n\n每个 Mod 只能出现一次，请删除重复的 Mod，然后再启动游戏。".to_string()
        } else {
            format!("你重复安装了多个相同的 Mod：\n - {}\n\n每个 Mod 只能出现一次，请删除重复的 Mod，然后再启动游戏。", names.join("\n - "))
        };
        add(&mut reasons, msg);
    }

    if log_all.contains("Incompatible mods found!") {
        let deps = missing_dependencies(log_all);
        if !deps.is_empty() {
            add(
                &mut reasons,
                format!(
                    "你所安装的 Mod 不兼容：\n - {}\n\n请根据上述信息进行对应处理，如果看不懂英文可以使用翻译软件。",
                    deps.join("\n - ")
                ),
            );
        } else if !reasons.iter().any(|r| r.contains("Fabric 提供了")) {
            add(&mut reasons, "你所安装的 Mod 不兼容，Mod 加载器可能已经提供了错误信息，请根据错误报告中的日志信息进行对应处理，如果看不懂英文可以使用翻译软件。".into());
        }
    }

    if log_all.contains("ModResolutionException") || log_all.contains("Mod resolution failed") {
        let already = reasons
            .iter()
            .any(|r| r.contains("Fabric 提供了") || r.contains("Mod 不兼容") || r.contains("前置 Mod"));
        if !already {
            let deps = missing_dependencies(log_all);
            if deps.is_empty() {
                add(&mut reasons, "由于未安装正确的前置 Mod，导致游戏退出。\n请根据错误报告中的日志信息进行对应处理，如果看不懂英文可以使用翻译软件。".into());
            } else {
                add(&mut reasons, format!("由于未安装正确的前置 Mod，导致游戏退出。\n缺失的依赖项：\n - {}\n\n请根据上述信息进行对应处理，如果看不懂英文可以使用翻译软件。", deps.join("\n - ")));
            }
        }
    }

    if let Some(mod_name) = line_value(log_mc, "Caught exception from ").or_else(|| line_value(log_all, "Caught exception from ")) {
        let name = mod_name.trim().trim_end_matches(':').to_string();
        if !name.is_empty() {
            add(&mut reasons, format!("名为 {name} 的 Mod 导致了游戏出错。\n你可以尝试禁用此 Mod，然后观察游戏是否还会崩溃。"));
        }
    }
    if log_crash.contains("-- MOD ") || log_all.contains("Mod File: ") {
        let mod_file = line_value(log_crash, "Mod File: ").or_else(|| line_value(log_all, "Mod File: "));
        if let Some(file) = mod_file {
            let name = jar_name(&file);
            if !name.is_empty() {
                add(&mut reasons, format!("名为 {name} 的 Mod 导致了游戏出错。\n你可以尝试禁用此 Mod，然后观察游戏是否还会崩溃。"));
            }
        }
    }
    if let Some(mod_id) = line_value(log_all, "Failed to create mod instance. ModID: ")
        .or_else(|| line_value(log_all, "Failed to create mod instance. ModId "))
    {
        let id = mod_id.split(',').next().unwrap_or(&mod_id).trim().to_string();
        if !id.is_empty() {
            add(&mut reasons, format!("名为 {id} 的 Mod 初始化失败，导致游戏无法继续加载。\n你可以尝试禁用此 Mod，然后观察游戏是否还会崩溃。"));
        }
    }
    if log_all.contains("from mod ") || log_all.contains("for mod ") {
        let mod_name = line_value(log_all, "from mod ")
            .or_else(|| line_value(log_all, "for mod "))
            .map(|v| v.split(['.', '/', ' ', ']']).next().unwrap_or("").trim().to_string())
            .filter(|v| !v.is_empty());
        let msg = if let Some(name) = mod_name {
            format!("名为 {name} 的 Mod 注入失败，导致游戏出错。\n这一般代表着它与其他 Mod 或当前环境不兼容，或是它存在 Bug。\n你可以尝试禁用此 Mod，然后观察游戏是否还会崩溃。")
        } else {
            "部分 Mod 注入失败，导致游戏出错。\n这一般代表着部分 Mod 与其他 Mod 或当前环境不兼容，或是它存在 Bug。\n你可以尝试逐步禁用 Mod，然后观察游戏是否还会崩溃，以此定位导致崩溃的 Mod。".to_string()
        };
        add(&mut reasons, msg);
    }
    if log_all.contains("An exception was thrown, the game will display an error screen and halt.") {
        if let Some(line) = log_all.lines().find(|l| l.contains("Exception: ")) {
            add(&mut reasons, format!("Forge 提供了以下错误信息：\n{}\n\n请根据上述信息进行对应处理，如果看不懂英文可以使用翻译软件。", line.trim()));
        } else {
            add(&mut reasons, "Forge 可能已经提供了错误信息，请根据错误报告中的日志信息进行对应处理，如果看不懂英文可以使用翻译软件。".into());
        }
    }
    if log_all.contains("Mod resolution failed") && !reasons.iter().any(|r| r.contains("Fabric") || r.contains("前置 Mod") || r.contains("Mod 不兼容")) {
        add(&mut reasons, "Mod 加载器可能已经提供了错误信息，请根据错误报告中的日志信息进行对应处理，如果看不懂英文可以使用翻译软件。".into());
    }
    if log_crash.contains("Block location: World: ") || log_all.contains("Block location: World: ") {
        let block = line_value(log_crash, "Block: ").or_else(|| line_value(log_all, "Block: "));
        let loc = line_value(log_crash, "Block location: World: ").or_else(|| line_value(log_all, "Block location: World: "));
        let msg = match (block, loc) {
            (Some(b), Some(l)) => format!("游戏似乎因为方块 {b}（{l}）出现了问题。\n\n你可以创建一个新世界，并观察游戏的运行情况：\n - 若正常运行，则是该方块导致出错，你或许需要使用一些方式删除此方块。\n - 若仍然出错，问题就可能来自其他原因……"),
            (Some(b), None) => format!("游戏似乎因为方块 {b} 出现了问题。\n\n你可以创建一个新世界，并观察游戏的运行情况：\n - 若正常运行，则是该方块导致出错，你或许需要使用一些方式删除此方块。\n - 若仍然出错，问题就可能来自其他原因……"),
            _ => "游戏似乎因为世界中的某些方块出现了问题。\n\n你可以创建一个新世界，并观察游戏的运行情况：\n - 若正常运行，则是某些方块导致出错，你或许需要删除该世界。\n - 若仍然出错，问题就可能来自其他原因……".to_string(),
        };
        add(&mut reasons, msg);
    }
    if log_crash.contains("Entity's Exact location: ") || log_all.contains("Entity's Exact location: ") {
        let entity = line_value(log_crash, "Entity Type: ").or_else(|| line_value(log_all, "Entity Type: "));
        let msg = if let Some(entity) = entity {
            format!("游戏因为实体 {entity} 导致了崩溃。")
        } else {
            "游戏因为玩家实体导致了崩溃。".to_string()
        };
        add(&mut reasons, msg);
    }

    (reasons, detail)
}

pub fn analyze(
    cfg: &McConfig,
    version_id: &str,
    state: &LaunchState,
) -> CrashReport {
    let game_dir = cfg.effective_game_dir(version_id);
    let latest_path = game_dir.join("logs").join("latest.log");
    let debug_path = game_dir.join("logs").join("debug.log");
    let crash_dir = game_dir.join("crash-reports");
    let crash_path = newest_in_dir(&crash_dir, |p| {
        p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("txt")).unwrap_or(false)
    });
    let hs_path = find_hs_err(&game_dir);
    let launch_path = PathBuf::from(state.log_path.trim());
    let use_game_logs = state.exit_code.is_some() || state.status == "exited" || state.status == "running";

    let log_latest = if use_game_logs {
        read_limited(&latest_path, 2_000_000).unwrap_or_default()
    } else {
        String::new()
    };
    let log_debug = if use_game_logs {
        read_limited(&debug_path, 2_000_000).unwrap_or_default()
    } else {
        String::new()
    };
    let log_crash = if use_game_logs {
        crash_path
            .as_ref()
            .and_then(|p| read_limited(p, 2_000_000))
            .unwrap_or_default()
    } else {
        String::new()
    };
    let log_hs = if use_game_logs {
        hs_path
            .as_ref()
            .and_then(|p| read_limited(p, 2_000_000))
            .unwrap_or_default()
    } else {
        String::new()
    };
    let log_launch = if use_game_logs {
        read_limited(&launch_path, 2_000_000).unwrap_or_default()
    } else {
        String::new()
    };

    let log_mc = if log_latest.is_empty() {
        log_launch.clone()
    } else if log_launch.is_empty() {
        log_latest.clone()
    } else {
        format!("{log_latest}\n{log_launch}")
    };
    let log_all = format!("{log_mc}\n{log_debug}\n{log_crash}\n{log_hs}");

    let (reasons, detail_lines) = analyze_reasons(&log_mc, &log_crash, &log_hs, &log_all);
    let error_text = state.error.as_deref().map(str::trim).unwrap_or("").to_string();
    let crash_like = !log_crash.is_empty() || !log_hs.is_empty() || state.exit_code.is_some();
    let mut message = if reasons.is_empty() {
        let mut fallback = String::from("很抱歉，NexBox 无法确定错误原因。");
        if crash_like {
            fallback.push_str("\n\n");
            fallback.push_str(FOOTER_VIEW);
            fallback.push('\n');
            fallback.push_str(FOOTER_HELP);
        }
        fallback
    } else {
        reasons.join("\n\n")
    };
    if !reasons.is_empty() && crash_like {
        message = with_footer(message, true);
    }
    let mut detail_parts: Vec<String> = Vec::new();
    if !error_text.is_empty() && !message.contains(&error_text) {
        detail_parts.push(format!("错误信息：{error_text}"));
    }
    for line in detail_lines {
        if !detail_parts.iter().any(|p| p == &line) {
            detail_parts.push(line);
        }
    }
    let tail_source = if !log_latest.is_empty() {
        log_latest
    } else if !log_launch.is_empty() {
        log_launch
    } else if !log_crash.is_empty() {
        log_crash
    } else {
        String::new()
    };
    let mut log_tail = if !tail_source.trim().is_empty() {
        tail_lines(&tail_source, 200)
    } else {
        state.log_tail.clone()
    };
    if log_tail.len() > 200 {
        log_tail = log_tail[log_tail.len() - 200..].to_vec();
    }
    let log_path = if latest_path.is_file() {
        latest_path.to_string_lossy().to_string()
    } else if crash_path.as_ref().map(|p| p.is_file()).unwrap_or(false) {
        crash_path.unwrap().to_string_lossy().to_string()
    } else if !state.log_path.trim().is_empty() {
        state.log_path.clone()
    } else {
        String::new()
    };
    CrashReport {
        title: "Minecraft 出现错误".to_string(),
        message,
        detail: detail_parts.join("\n"),
        log_path,
        log_tail,
        version: version_id.to_string(),
        exit_code: state.exit_code,
    }
}

fn zip_add(writer: &mut zip::ZipWriter<fs::File>, name: &str, bytes: &[u8]) -> Result<(), String> {
    let options = zip::write::SimpleFileOptions::default()
        .compression_method(zip::CompressionMethod::Deflated);
    writer
        .start_file(name, options)
        .map_err(|e| format!("写入错误报告失败: {e}"))?;
    writer
        .write_all(bytes)
        .map_err(|e| format!("写入错误报告失败: {e}"))
}

pub fn export_report(
    data_dir: &Path,
    cfg: &McConfig,
    version_id: &str,
    state: &LaunchState,
    report: &CrashReport,
) -> Result<String, String> {
    let out_dir = config::mc_dir(data_dir).join("error-reports");
    fs::create_dir_all(&out_dir).map_err(|e| format!("创建错误报告目录失败: {e}"))?;
    let path = out_dir.join(format!("错误报告-{}.zip", config::now_ms()));
    let file = fs::File::create(&path).map_err(|e| format!("创建错误报告失败: {e}"))?;
    let mut writer = zip::ZipWriter::new(file);
    let analysis = format!(
        "{}\n\n{}\n\n{}\n\n日志路径：{}\n",
        report.title, report.message, report.detail, report.log_path
    );
    zip_add(&mut writer, "分析结果.txt", analysis.as_bytes())?;
    zip_add(
        &mut writer,
        "游戏崩溃前的输出.txt",
        report.log_tail.join("\r\n").as_bytes(),
    )?;
    let game_dir = cfg.effective_game_dir(version_id);
    let mut extra_files: Vec<(String, PathBuf)> = Vec::new();
    for (name, p) in [
        ("latest.log", game_dir.join("logs").join("latest.log")),
        ("debug.log", game_dir.join("logs").join("debug.log")),
    ] {
        if p.is_file() {
            extra_files.push((name.to_string(), p));
        }
    }
    let crash_dir = game_dir.join("crash-reports");
    if let Some(p) = newest_in_dir(&crash_dir, |p| {
        p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("txt")).unwrap_or(false)
    }) {
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("crash-report.txt")
            .to_string();
        extra_files.push((name, p));
    }
    if let Some(p) = find_hs_err(&game_dir) {
        let name = p
            .file_name()
            .and_then(|n| n.to_str())
            .unwrap_or("hs_err.log")
            .to_string();
        extra_files.push((name, p));
    }
    let launch_path = PathBuf::from(state.log_path.trim());
    if launch_path.is_file() {
        let is_same = extra_files.iter().any(|(_, p)| {
            p.file_name() == launch_path.file_name()
        });
        if !is_same {
            extra_files.push(("启动日志.log".to_string(), launch_path));
        }
    }
    for (name, p) in extra_files {
        if let Ok(bytes) = fs::read(&p) {
            zip_add(&mut writer, &name, &bytes)?;
        }
    }
    writer
        .finish()
        .map_err(|e| format!("写入错误报告失败: {e}"))?;
    Ok(path.to_string_lossy().to_string())
}
