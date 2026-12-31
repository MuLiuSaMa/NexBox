//! Shared data model for the Dynamic Island store, snapshots and bridges.
//! 1:1 port of `src/components/ui/dynamic-island.tsx` types and text helpers.

use std::rc::Rc;
use std::sync::OnceLock;
use std::time::Instant;

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::state::AppState;
use rune::Tx;

pub type IslandCallback = Rc<dyn Fn(&mut AppState, &mut Tx)>;

/// Monotonic process-local clock in seconds, shared by all Rune windows on the UI thread.
pub fn now_mono() -> f64 {
    static START: OnceLock<Instant> = OnceLock::new();
    START.get_or_init(Instant::now).elapsed().as_secs_f64()
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DurationSpec {
    /// React `duration: undefined` -> default 2000ms.
    Default,
    /// React `duration: null` -> never auto close.
    Never,
    Ms(f64),
}

impl Default for DurationSpec {
    fn default() -> Self { Self::Default }
}

impl DurationSpec {
    pub fn to_ms(self) -> Option<f64> {
        match self {
            DurationSpec::Default => Some(2000.0),
            DurationSpec::Never => None,
            DurationSpec::Ms(v) => Some(v),
        }
    }
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct TunnelInfo {
    #[serde(default)]
    pub ip: String,
    #[serde(default)]
    pub players: i64,
    #[serde(default)]
    pub role: String,
    #[serde(default)]
    pub stage: String,
    #[serde(default)]
    pub game: String,
}

#[derive(Clone)]
pub enum ClickAction {
    Navigate(String),
    InstallUpdate(String),
    Custom(IslandCallback),
}

/// Internal store item (`IslandItem` in dynamic-island.tsx).
#[derive(Clone)]
pub struct IslandItem {
    pub id: String,
    pub title: Option<String>,
    pub description: Option<String>,
    pub status: String,
    pub duration_ms: Option<f64>,
    pub is_closable: Option<bool>,
    pub icon_key: Option<String>,
    pub on_close_complete: Option<IslandCallback>,
    pub persistent: bool,
    pub priority_low: bool,
    pub progress: Option<f32>,
    pub click_action: Option<ClickAction>,
    pub kind: Option<String>,
    pub tunnel: Option<TunnelInfo>,
    /// Monotonic deadline (`now_mono()` seconds) for auto-close; `None` = timer cleared.
    pub close_at: Option<f64>,
}

fn default_status() -> String { "info".to_string() }

/// Serializable cross-window item (`RemoteIslandItem` in dynamic-island.tsx).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RemoteItem {
    pub id: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub title: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    #[serde(default = "default_status")]
    pub status: String,
    #[serde(default)]
    pub duration: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon_key: Option<String>,
    #[serde(default)]
    pub persistent: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub progress: Option<f32>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub kind: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tunnel: Option<TunnelInfo>,
    #[serde(default)]
    pub has_click: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub is_closable: Option<bool>,
}

impl IslandItem {
    pub fn has_click(&self) -> bool { self.click_action.is_some() }

    pub fn to_remote(&self) -> RemoteItem {
        RemoteItem {
            id: self.id.clone(),
            title: self.title.clone(),
            description: self.description.clone(),
            status: self.status.clone(),
            duration: self.duration_ms,
            icon_key: self.icon_key.clone(),
            persistent: self.persistent,
            progress: self.progress,
            kind: self.kind.clone(),
            tunnel: self.tunnel.clone(),
            has_click: self.has_click(),
            is_closable: self.is_closable,
        }
    }

    pub fn patched(&self, patch: &IslandPatch) -> IslandItem {
        let mut out = self.clone();
        if let Some(v) = &patch.title { out.title = Some(v.clone()); }
        if let Some(v) = &patch.description { out.description = Some(v.clone()); }
        if let Some(v) = &patch.status { out.status = v.clone(); }
        if let Some(v) = &patch.icon_key { out.icon_key = Some(v.clone()); }
        if let Some(v) = &patch.progress { out.progress = *v; }
        if let Some(v) = &patch.kind { out.kind = Some(v.clone()); }
        if let Some(v) = &patch.tunnel { out.tunnel = Some(v.clone()); }
        if let Some(v) = &patch.on_click { out.click_action = Some(v.clone()); }
        if let Some(v) = patch.is_closable { out.is_closable = Some(v); }
        out
    }
}

/// Full options for `show` / `showPersistent` (`IslandOptions` in dynamic-island.tsx).
#[derive(Default, Clone)]
pub struct IslandOptions {
    pub id: Option<String>,
    pub title: Option<String>,
    pub description: Option<String>,
    pub status: Option<String>,
    pub duration: DurationSpec,
    pub is_closable: Option<bool>,
    pub icon_key: Option<String>,
    pub persistent: bool,
    pub priority_low: bool,
    pub progress: Option<f32>,
    pub on_click: Option<ClickAction>,
    pub on_close_complete: Option<IslandCallback>,
    pub kind: Option<String>,
    pub tunnel: Option<TunnelInfo>,
}

impl IslandOptions {
    pub fn new(title: impl Into<String>) -> Self {
        Self { title: Some(title.into()), ..Default::default() }
    }
}

/// Partial options for `updatePersistent` (`{ ...base, ...options }` merge semantics).
/// `None` field = omitted in JS object -> keep `base` value.
#[derive(Default, Clone)]
pub struct IslandPatch {
    pub title: Option<String>,
    pub description: Option<String>,
    pub status: Option<String>,
    pub icon_key: Option<String>,
    /// `None` = keep base progress; `Some(None)` = explicit `undefined` (clear); `Some(Some(v))` = set.
    pub progress: Option<Option<f32>>,
    pub kind: Option<String>,
    pub tunnel: Option<TunnelInfo>,
    pub on_click: Option<ClickAction>,
    pub is_closable: Option<bool>,
}

impl IslandPatch {
    pub fn progress_only(pct: f32) -> Self {
        Self { progress: Some(Some(pct)), ..Default::default() }
    }

    pub fn from_options(o: &IslandOptions) -> Self {
        Self {
            title: o.title.clone(),
            description: o.description.clone(),
            status: o.status.clone(),
            icon_key: o.icon_key.clone(),
            progress: o.progress.map(Some),
            kind: o.kind.clone(),
            tunnel: o.tunnel.clone(),
            on_click: o.on_click.clone(),
            is_closable: o.is_closable,
        }
    }
}

pub fn build_item(opts: &IslandOptions, default_icon: Option<&str>) -> IslandItem {
    let status = opts.status.clone().unwrap_or_else(default_status);
    let icon_key = match (&opts.icon_key, default_icon) {
        (Some(k), _) => Some(k.clone()),
        (None, Some(d)) if status == "success" || status == "info" => Some(d.to_string()),
        _ => None,
    };
    let duration_ms = opts.duration.to_ms();
    IslandItem {
        id: String::new(), // filled by store (`options.id ?? island-${++idSeed}`)
        title: opts.title.clone(),
        description: opts.description.clone(),
        status,
        duration_ms,
        is_closable: opts.is_closable,
        icon_key,
        on_close_complete: opts.on_close_complete.clone(),
        persistent: opts.persistent,
        priority_low: opts.priority_low,
        progress: opts.progress,
        click_action: opts.on_click.clone(),
        kind: opts.kind.clone(),
        tunnel: opts.tunnel.clone(),
        close_at: None,
    }
}

pub fn arm_close_at(item: &mut IslandItem, now: f64) {
    match item.duration_ms {
        Some(d) if d > 0.0 && d.is_finite() => item.close_at = Some(now + d / 1000.0),
        _ => item.close_at = None,
    }
}

/* ------------------------------------------------------------------ */
/* shortenMessage / shortenVerb (dynamic-island.tsx lines 153-261)      */
/* ------------------------------------------------------------------ */

const SHORT_VERBS: &[&str] = &[
    "未找到", "未检测到", "未发现", "已限制", "已优化", "已恢复", "已启用", "已禁用", "已清除",
    "已清理", "已设置", "已应用", "已暂停", "已更新", "已重置", "已关闭", "已开启", "已锁定",
    "已解锁", "已添加", "已删除", "已保存", "已安装", "已复制", "已上传", "已下载", "已提升",
    "已分配", "导入失败", "应用失败",
];

pub fn shorten_message(text: &str) -> String {
    let t = text.trim();
    if t.is_empty() { return t.to_string(); }
    let bytes = t.as_bytes();
    if bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':' {
        let rest = t[2..].trim();
        if !rest.is_empty() {
            let shortened = shorten_verb(rest);
            if shortened != rest {
                return format!("{} {}", &t[..1], shortened);
            }
            return t.to_string();
        }
    }
    shorten_verb(t)
}

fn shorten_verb(t0: &str) -> String {
    let mut t = t0.trim().to_string();
    for v in SHORT_VERBS {
        if t.starts_with(v) { return v.to_string(); }
    }
    if t.contains("需要管理员权限") { return "需要管理员权限".to_string(); }
    if t.contains("应用注册表强制限制") { return "已限制".to_string(); }
    if t.contains("IFEO 强制优先级") {
        return if t.contains("清除") { "已清除".to_string() } else { "已应用".to_string() };
    }
    if t.contains("分配指定核心") { return "已分配".to_string(); }

    if t.contains("完成") || t.contains("成功") {
        if t.contains("优化") || t.contains("整理") { return "已优化".to_string(); }
        if t.contains("恢复") { return "已恢复".to_string(); }
        if t.contains("清理") { return "已清理".to_string(); }
        if t.contains("清除") { return "已清除".to_string(); }
        if t.contains("更新") { return "已更新".to_string(); }
        if t.contains("安装") { return "已安装".to_string(); }
        if t.contains("下载") { return "已下载".to_string(); }
        if t.contains("上传") { return "已上传".to_string(); }
        if t.contains("应用") { return "已应用".to_string(); }
        if t.contains("保存") { return "已保存".to_string(); }
        if t.contains("复制") { return "已复制".to_string(); }
        if t.contains("重置") { return "已重置".to_string(); }
    } else {
        let lower = t.to_lowercase();
        if lower.contains("complete") || lower.contains("done") || lower.contains("finished") || lower.contains("successful") {
            if lower.contains("optimiz") || lower.contains("trim") || lower.contains("defrag") { return "Optimized".to_string(); }
            if lower.contains("restor") { return "Restored".to_string(); }
            if lower.contains("clean") { return "Cleaned".to_string(); }
            if lower.contains("clear") { return "Cleared".to_string(); }
            if lower.contains("updat") { return "Updated".to_string(); }
            if lower.contains("install") { return "Installed".to_string(); }
            if lower.contains("download") { return "Downloaded".to_string(); }
            if lower.contains("upload") { return "Uploaded".to_string(); }
            if lower.contains("appl") { return "Applied".to_string(); }
            if lower.contains("sav") { return "Saved".to_string(); }
            if lower.contains("cop") { return "Copied".to_string(); }
            if lower.contains("reset") { return "Reset".to_string(); }
        }
    }

    for sep in ["。", "，", "：", ":", "（", "("] {
        if let Some(idx) = t.find(sep) {
            if idx > 0 {
                t = t[..idx].trim().to_string();
                break;
            }
        }
    }
    t
}

/// Infer a semantic island `iconKey` for plain `s.toast` messages (React `iconKey` equivalents).
/// `None` falls back to the status icon (or the loading spinner).
pub fn infer_toast_icon_key(message: &str, status: &str) -> Option<&'static str> {
    if status == "loading" {
        return None;
    }
    let lower = message.to_lowercase();
    let has = |k: &str| message.contains(k) || lower.contains(k);
    let key = if has("游戏") || has("联机") {
        "gamepad"
    } else if has("下载") || has("download") {
        "download"
    } else if has("上传") || has("upload") {
        "upload"
    } else if has("内存") {
        "memory"
    } else if has("清理") || has("缓存") || has("垃圾") {
        "clean"
    } else if has("静音") {
        "mute"
    } else if has("音量") {
        "volume"
    } else if has("麦克风") {
        "mic"
    } else if has("音频") || has("音效") || has("均衡器") {
        "audio"
    } else if has("音乐") || has("歌曲") || has("歌词") || has("播放") {
        "music"
    } else if has("网络") || has("加速") || has("代理") || has("测速") || has("ping") {
        "network"
    } else if has("蓝牙") {
        "bluetooth"
    } else if has("磁盘") || has("硬盘") || has("存储") {
        "disk"
    } else if has("显卡") || has("gpu") {
        "gpu"
    } else if has("处理器") || has("核心") || has("亲和") || has("cpu") {
        "cpu"
    } else if has("鼠标") {
        "mouse"
    } else if has("准星") || has("准心") {
        "target"
    } else if has("壁纸") || has("背景") || has("图片") || has("截图") || has("封面") {
        "image"
    } else if has("滤镜") || has("色温") {
        "filter"
    } else if has("亮度") {
        "sun"
    } else if has("屏幕") || has("显示") {
        "monitor"
    } else if has("复制") || has("拷贝") {
        "copy"
    } else if has("快捷键") || has("热键") {
        "keyboard"
    } else if has("解锁") {
        "unlock"
    } else if has("权限") || has("管理员") || has("密码") || has("锁定") {
        "lock"
    } else if has("电源") || has("性能") || has("省电") {
        "power"
    } else if has("路径") || has("目录") || has("文件夹") {
        "folder"
    } else if has("文件") {
        "file"
    } else if has("搜索") {
        "search"
    } else if has("收藏") || has("点赞") {
        "heart"
    } else if has("设置") || has("配置") || has("选项") || has("参数") {
        "settings"
    } else {
        return None;
    };
    Some(key)
}

/* ------------------------------------------------------------------ */
/* Misc helpers                                                         */
/* ------------------------------------------------------------------ */

/// `t(key)` with fallback when i18n key itself is returned untranslated (React `t(k) || fallback`).
pub fn t_or(key: &str, fallback: &str) -> String {
    let s = crate::i18n::t(key);
    if (s.is_empty() || s == key) && !fallback.is_empty() { fallback.to_string() } else { s }
}

/// `accel-island-bridge.tsx` `formatSpeed`.
pub fn format_speed(bps: f64) -> String {
    if !bps.is_finite() || bps <= 0.0 { return "0 KB/s".to_string(); }
    let units = ["B", "KB", "MB", "GB"];
    let mut v = bps;
    let mut i = 0usize;
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    let num = if v >= 100.0 || i == 0 { format!("{}", v.round() as i64) } else { format!("{:.1}", v) };
    format!("{} {}/s", num, units[i])
}

/// `formatMusicTime` (`dynamic-island.tsx` line 951).
pub fn format_music_time(sec: f64) -> String {
    if !sec.is_finite() || sec < 0.0 { return "0:00".to_string(); }
    let s = (sec % 60.0).floor() as i64;
    let m = (sec / 60.0).floor() as i64;
    format!("{}:{:02}", m, s)
}

/// `island-remote-bridge.tsx` `toSeconds`.
pub fn to_seconds(v: f64) -> f64 {
    if !v.is_finite() || v <= 0.0 { return 0.0; }
    if v > 3600.0 { v / 1000.0 } else { v }
}

/// `island-remote-bridge.tsx` `safeCover`.
pub fn safe_cover(cover: &str) -> String {
    if cover.is_empty() { return String::new(); }
    if cover.starts_with("blob:") { return String::new(); }
    if cover.starts_with("data:") && cover.len() > 400_000 { return String::new(); }
    cover.to_string()
}

/// Non-empty string helper (JS truthiness on `string`).
pub fn non_empty(v: &Option<String>) -> Option<&str> {
    v.as_deref().filter(|s| !s.is_empty())
}

pub fn json_f64(v: &Value, key: &str) -> f64 {
    v.get(key).and_then(|x| x.as_f64()).unwrap_or(0.0)
}

pub fn json_i64(v: &Value, key: &str) -> i64 {
    v.get(key).and_then(|x| x.as_i64()).unwrap_or(0)
}

pub fn json_str(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}
