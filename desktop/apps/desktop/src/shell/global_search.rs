//! 1:1 port of `src/components/ui/global-search.tsx` and `src/config/search-index.ts`.
//! 180x32 trigger input with Search icon + Ctrl/K kbd hints, anchored 320x400 glass/solid dropdown,
//! grouped categories in `categoryOrder`, ArrowUp/ArrowDown/Enter/Escape keyboard support,
//! Ctrl+K global open shortcut, 150ms debounce and 240ms post-close clear.

use std::time::Duration;

use rune::{col, el, icon, row, text, text_input, BackdropBlur, Color, El, Key, KeyEvent, ScrollSpec, Shadow, Side, Align, TextEdit, Tx};

use crate::glass::{self};
use crate::icons;
use crate::i18n::t;
use crate::shell::ui_state::{with_ui, with_ui_mut};
use crate::state::AppState;
use crate::theme::{hex, rgba, ts};

const SEARCH_INPUT_KEY: &str = "global-search-input";
const SEARCH_TRIGGER_KEY: &str = "global-search-trigger";

fn search_edit_ptr() -> *mut TextEdit {
    static PTR: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let addr = *PTR.get_or_init(|| Box::into_raw(Box::new(TextEdit::new(""))) as usize);
    addr as *mut TextEdit
}

fn search_edit_access(s: &mut AppState) -> &mut TextEdit {
    let _ = s;
    unsafe { &mut *search_edit_ptr() }
}

fn edit_snapshot() -> TextEdit {
    unsafe { (*search_edit_ptr()).clone() }
}

fn edit_text() -> String {
    unsafe { (*search_edit_ptr()).text.clone() }
}

fn clear_edit() {
    unsafe { (*search_edit_ptr()).clear() };
}

fn set_edit_focus(focused: bool) {
    unsafe { (*search_edit_ptr()).focused = focused };
}

pub fn is_open() -> bool {
    with_ui(|u| u.search_open)
}

pub fn open_search(s: &mut AppState, tx: &mut Tx) {
    let _ = s;
    with_ui_mut(|u| {
        u.search_open = true;
        u.search_closed_at = -100.0;
    });
    set_edit_focus(true);
    tx.focus(SEARCH_INPUT_KEY, false);
    tx.wake_after(Duration::from_millis(60));
}

pub fn close_search(s: &mut AppState, tx: &mut Tx) {
    let _ = s;
    let was_open = with_ui_mut(|u| {
        let w = u.search_open;
        u.search_open = false;
        u.search_closed_at = u.now;
        w
    });
    if was_open {
        set_edit_focus(false);
        tx.blur();
    }
}

#[derive(Clone)]
struct SearchItem {
    id: String,
    name_key: String,
    path: String,
    icon_name: &'static str,
    category: &'static str,
    keywords: Vec<String>,
    run_tool: bool,
    tool_id: Option<String>,
}

const CATEGORY_ORDER: &[&str] = &["page", "builtin-tool", "optimization", "thirdparty-tool"];

fn category_label_key(cat: &str) -> &'static str {
    match cat {
        "page" => "search.categories.pages",
        "builtin-tool" => "search.categories.builtinTools",
        "optimization" => "search.categories.optimization",
        "thirdparty-tool" => "search.categories.thirdpartyTools",
        _ => "search.categories.pages",
    }
}

struct RawIndex {
    id: &'static str,
    name_key: &'static str,
    path: &'static str,
    icon: &'static str,
    category: &'static str,
    keywords: &'static [&'static str],
    non_store: bool,
}

const SEARCH_INDEX: &[RawIndex] = &[
    RawIndex { id: "home", name_key: "sidebar.home", path: "/", icon: "Home", category: "page", keywords: &["首页", "主页", "home", "main"], non_store: false },
    RawIndex { id: "hardware", name_key: "sidebar.hardware", path: "/hardware", icon: "Cpu", category: "page", keywords: &["硬件", "信息", "hardware", "cpu", "gpu", "显卡", "处理器"], non_store: false },
    RawIndex { id: "tools", name_key: "sidebar.tools", path: "/tools", icon: "Wrench", category: "page", keywords: &["工具", "tools", "工具箱"], non_store: true },
    RawIndex { id: "builtin-tools", name_key: "sidebar.builtinTools", path: "/builtin-tools", icon: "Package", category: "page", keywords: &["内置", "工具", "builtin", "tools"], non_store: false },
    RawIndex { id: "optimization", name_key: "sidebar.optimization", path: "/optimization", icon: "TrendingUp", category: "page", keywords: &["优化", "optimization", "性能"], non_store: false },
    RawIndex { id: "delta-force", name_key: "sidebar.deltaForce", path: "/delta-force", icon: "Crosshair", category: "page", keywords: &["三角洲", "delta", "force", "密码", "改枪码", "战绩"], non_store: false },
    RawIndex { id: "delta-force-streamers", name_key: "streamerSettings.title", path: "/delta-force/streamers", icon: "Users", category: "page", keywords: &["主播", "主播设置", "streamer", "delta", "三角洲", "配置", "外设"], non_store: false },
    RawIndex { id: "delta-force-random-equipment", name_key: "deltaForce.roulette.title", path: "/delta-force/random-equipment", icon: "Dices", category: "page", keywords: &["随机装备", "装备", "随机", "三角洲", "delta", "roulette", "loadout"], non_store: false },
    RawIndex { id: "delta-force-stats", name_key: "deltaForce.stats", path: "/delta-force/stats", icon: "BarChart3", category: "page", keywords: &["战绩", "战绩分析", "统计", "数据", "三角洲", "delta", "stats"], non_store: false },
    RawIndex { id: "delta-force-other-platforms", name_key: "deltaForce.otherPlatforms.title", path: "/delta-force/other-platforms", icon: "Globe", category: "page", keywords: &["改枪码", "改枪码平台", "其他平台", "三角洲", "delta", "gun", "codes", "platform"], non_store: false },
    RawIndex { id: "steam", name_key: "sidebar.steam", path: "/steam", icon: "Gamepad2", category: "page", keywords: &["steam", "Steam管理", "游戏管理", "账户", "游戏库", "库", "已安装", "卸载"], non_store: false },
    RawIndex { id: "minecraft", name_key: "sidebar.minecraft", path: "/minecraft", icon: "Gamepad2", category: "page", keywords: &["mc", "minecraft", "我的世界", "MC启动器", "启动器", "正版", "离线", "实例", "下载", "联机", "资源", "整合包", "模组", "光影", "资源包", "数据包", "curseforge", "modrinth", "launcher"], non_store: false },
    RawIndex { id: "music", name_key: "sidebar.music", path: "/music", icon: "Music", category: "page", keywords: &["音乐", "播放器", "music", "player", "网易云", "netease", "咪咕", "migu", "酷狗", "kugou", "QQ音乐", "汽水", "qishui"], non_store: false },
    RawIndex { id: "custom", name_key: "sidebar.custom", path: "/custom", icon: "LayoutGrid", category: "page", keywords: &["自定义", "自定义页面", "custom", "dashboard", "layout", "卡片"], non_store: false },
    RawIndex { id: "settings", name_key: "sidebar.settings", path: "/settings", icon: "Settings", category: "page", keywords: &["设置", "settings", "配置"], non_store: false },
    RawIndex { id: "display-filter", name_key: "sidebar.displayFilter", path: "/display-filter", icon: "Palette", category: "builtin-tool", keywords: &["滤镜", "显示器", "display", "filter", "色彩", "色温"], non_store: false },
    RawIndex { id: "disk-health", name_key: "sidebar.diskHealth", path: "/disk-health", icon: "HardDrive", category: "builtin-tool", keywords: &["磁盘健康", "硬盘健康", "硬盘", "磁盘", "disk", "health", "smart", "温度", "检测"], non_store: false },
    RawIndex { id: "website-acceleration", name_key: "sidebar.websiteAcceleration", path: "/website-acceleration", icon: "Globe", category: "builtin-tool", keywords: &["网站加速", "网页加速", "github加速", "steam加速", "hosts", "website", "accelerate", "github"], non_store: false },
    RawIndex { id: "nic-aggregation", name_key: "sidebar.nicAggregation", path: "/nic-aggregation", icon: "Network", category: "builtin-tool", keywords: &["网卡聚合", "多网卡", "带宽叠加", "聚合", "网卡", "代理", "nic", "aggregate", "aggregation", "proxy", "load balance", "multipath"], non_store: false },
    RawIndex { id: "crosshair", name_key: "sidebar.crosshair", path: "/crosshair", icon: "Crosshair", category: "builtin-tool", keywords: &["准心", "准星", "crosshair", "瞄准"], non_store: false },
    RawIndex { id: "autoclicker", name_key: "sidebar.autoclicker", path: "/autoclicker", icon: "MousePointerClick", category: "builtin-tool", keywords: &["连点器", "连点", "自动点击", "鼠标", "点击", "autoclicker", "clicker", "连发", "cps"], non_store: false },
    RawIndex { id: "overlay-panel", name_key: "sidebar.overlayPanel", path: "/overlay-panel", icon: "Layout", category: "builtin-tool", keywords: &["悬浮", "overlay", "面板", "监控"], non_store: false },
    RawIndex { id: "gpu-rename", name_key: "sidebar.gpuRename", path: "/gpu-rename", icon: "Cpu", category: "builtin-tool", keywords: &["显卡", "改写", "gpu", "rename", "伪装"], non_store: false },
    RawIndex { id: "cpu-rename", name_key: "sidebar.cpuRename", path: "/cpu-rename", icon: "Cpu", category: "builtin-tool", keywords: &["cpu", "处理器", "改名", "改名卡", "娱乐", "rename"], non_store: false },
    RawIndex { id: "mouse-polling", name_key: "sidebar.mousePolling", path: "/mouse-polling", icon: "Activity", category: "builtin-tool", keywords: &["鼠标", "轮询率", "回报率", "polling", "rate", "hz", "抖动", "外设"], non_store: false },
    RawIndex { id: "game-tunnel", name_key: "sidebar.gameTunnel", path: "/game-tunnel", icon: "Waypoints", category: "builtin-tool", keywords: &["游戏联机", "联机助手", "联机", "虚拟局域网", "局域网", "房间码", "邀请码", "easytier", "我的世界", "minecraft", "泰拉瑞亚", "terraria", "星露谷", "stardew", "幻兽帕鲁", "palworld", "联机游戏", "lan", "tunnel", "coop"], non_store: false },
    RawIndex { id: "nvidia-driver", name_key: "sidebar.nvidiaDriver", path: "/nvidia-driver", icon: "Tv2", category: "builtin-tool", keywords: &["显卡设置", "nvidia", "驱动", "垂直同步", "纹理", "抗锯齿", "fxaa", "帧率", "电源", "各向异性过滤", "nvapi", "3d设置", "g-sync", "vr", "分辨率", "显示器", "切换分辨率", "resolution"], non_store: false },
    RawIndex { id: "resolution-converter", name_key: "sidebar.resolutionConverter", path: "/resolution-converter", icon: "Monitor", category: "builtin-tool", keywords: &["分辨率", "换算", "resolution", "converter", "比例"], non_store: false },
    RawIndex { id: "dlss-preset", name_key: "sidebar.dlssPreset", path: "/dlss-preset", icon: "Zap", category: "builtin-tool", keywords: &["dlss", "预设", "preset", "三角洲", "delta", "force", "nvidia", "模型"], non_store: false },
    RawIndex { id: "audio-eq", name_key: "sidebar.audioEq", path: "/audio-eq", icon: "Volume2", category: "builtin-tool", keywords: &["EQ", "调音", "均衡器", "音频", "声卡", "equalizer", "audio", "fxsound", "音效"], non_store: false },
    RawIndex { id: "nvidia-driver-download", name_key: "sidebar.nvidiaDriverDownload", path: "/nvidia-driver-download", icon: "Download", category: "builtin-tool", keywords: &["nvidia", "驱动下载", "显卡驱动", "下载驱动", "下载", "历史版本", "geforce", "driver", "download", "英伟达"], non_store: true },
    RawIndex { id: "nvidia-recording", name_key: "sidebar.nvidiaRecording", path: "/nvidia-recording", icon: "Video", category: "builtin-tool", keywords: &["n卡", "nvidia", "英伟达", "录制", "录制管理", "回放", "高光", "视频", "instant replay", "recording", "清理"], non_store: false },
    RawIndex { id: "memory-limit", name_key: "optimization.memoryLimit.title", path: "/optimize/memory-limit", icon: "Cpu", category: "optimization", keywords: &["内存", "限制", "memory", "limit", "优化"], non_store: false },
    RawIndex { id: "memory-cleanup", name_key: "optimization.memoryCleanup.title", path: "/optimize/memory-cleanup", icon: "MemoryStick", category: "optimization", keywords: &["内存", "清理", "memory", "cleanup", "释放", "优化"], non_store: false },
    RawIndex { id: "ace-optimize", name_key: "optimization.aceOptimize.title", path: "/optimize/ace-optimize", icon: "Gauge", category: "optimization", keywords: &["ace", "优化", "反作弊", "sguard", "进程"], non_store: false },
    RawIndex { id: "game-process-optimize", name_key: "optimization.gameProcessOptimize.title", path: "/optimize/game-process-optimize", icon: "Gamepad2", category: "optimization", keywords: &["游戏", "进程优化", "核心", "优先级", "三角洲", "delta", "game", "process", "affinity", "自动优化"], non_store: false },
    RawIndex { id: "shader-cache", name_key: "shaderCache.title", path: "/optimize/shader-cache", icon: "Trash2", category: "optimization", keywords: &["着色器", "缓存", "shader", "cache", "清理", "nvidia", "amd", "intel", "directx"], non_store: false },
    RawIndex { id: "pso-cache", name_key: "psoCache.title", path: "/optimize/pso-cache", icon: "Database", category: "optimization", keywords: &["pso", "缓存", "三角洲", "delta", "deltaforce", "着色器", "pipeline", "清理"], non_store: false },
    RawIndex { id: "power-management", name_key: "optimization.powerManagement.title", path: "/optimize/power-management", icon: "Battery", category: "optimization", keywords: &["电源", "管理", "power", "management", "电源计划", "高性能", "处理器", "CPU", "散热", "boost", "睿频", "核心停放", "高级设置"], non_store: false },
    RawIndex { id: "storage-clean", name_key: "storageClean.title", path: "/optimize/storage-clean", icon: "HardDrive", category: "optimization", keywords: &["存储", "清理", "storage", "clean", "磁盘", "垃圾", "临时文件", "缓存"], non_store: false },
    RawIndex { id: "startup-manager", name_key: "optimization.startupManager.title", path: "/optimize/startup-manager", icon: "List", category: "optimization", keywords: &["启动", "startup", "开机自启", "管理"], non_store: false },
    RawIndex { id: "system-optimizer", name_key: "systemOptimizer.pageTitle", path: "/system-optimizer", icon: "Settings2", category: "optimization", keywords: &["系统优化", "system", "optimizer", "注册表", "服务", "性能", "隐私", "游戏", "一键优化"], non_store: false },
    RawIndex { id: "windows-update", name_key: "windowsUpdate.pageTitle", path: "/optimize/windows-update", icon: "Download", category: "optimization", keywords: &["关闭更新", "禁用更新", "windows更新", "自动更新", "Windows Update", "wuauserv", "停止更新", "系统更新"], non_store: false },
    RawIndex { id: "speedtest", name_key: "sidebar.speedtest", path: "/speedtest", icon: "Gauge", category: "builtin-tool", keywords: &["测速", "网速", "speed", "test", "宽带", "延迟", "下载", "上传", "ping", "jitter", "丢包"], non_store: false },
    RawIndex { id: "runtime-repair", name_key: "sidebar.runtimeRepair", path: "/runtime-repair", icon: "Braces", category: "builtin-tool", keywords: &["运行库", "运行库修复", "运行库补全", "vc++", "vc", "redist", "visual c++", "directx", "dx", ".net", "net framework", "runtime", "修复", "缺失", "库"], non_store: false },
    RawIndex { id: "dotnet-completion", name_key: "sidebar.dotnetCompletion", path: "/dotnet-completion", icon: "DotnetLogo", category: "builtin-tool", keywords: &[".net", "dotnet", "dotnet runtime", ".net runtime", ".net sdk", "sdk", "asp.net", "aspnetcore", "windows desktop runtime", "net framework", "运行时", "环境补全", "补全", "安装", "runtime", "framework", "缺失"], non_store: false },
    RawIndex { id: "vtx-virtualization", name_key: "sidebar.vtxVirtualization", path: "/vtx-virtualization", icon: "ShieldCheck", category: "builtin-tool", keywords: &["VT-X", "vt-x", "VTX", "虚拟化", "virtualization", "内存完整性", "内核隔离", "hypervisor", "hyper-v", "hyperv", "VBS", "HypervisorEnforcedCodeIntegrity", "弹窗", "反作弊", "安全中心"], non_store: false },
    RawIndex { id: "vac-repair", name_key: "sidebar.vacRepair", path: "/vac-repair", icon: "Swords", category: "builtin-tool", keywords: &["CS:GO", "CSGO", "CS2", "VAC", "反作弊", "steamservice", "Steam服务", "Steam 服务", "启动器", "修复", "vac修复", "vac 修复", "被封", "屏蔽"], non_store: false },
    RawIndex { id: "app-manager", name_key: "sidebar.appManager", path: "/app-manager", icon: "Boxes", category: "builtin-tool", keywords: &["应用", "应用管理", "卸载", "已安装", "软件", "管理", "app", "uninstall", "installed", "打开"], non_store: false },
    RawIndex { id: "hidden-features", name_key: "sidebar.hiddenFeatures", path: "/hidden-features", icon: "FlaskConical", category: "builtin-tool", keywords: &["隐藏功能", "功能开关", "feature flag", "featureflags", "vivetool", "vive", "velocity", "实验功能", "A/B", "feature id", "功能配置", "hidden features"], non_store: false },
    RawIndex { id: "context-menu", name_key: "sidebar.contextMenu", path: "/context-menu", icon: "MousePointer2", category: "builtin-tool", keywords: &["右键菜单", "右键", "context", "menu", "shell", "此电脑", "网盘", "onedrive", "命名空间", "namespace"], non_store: false },
    RawIndex { id: "network-optimizer", name_key: "networkOptimize.pageTitle", path: "/optimize/network-optimizer", icon: "Network", category: "optimization", keywords: &["网络优化", "network", "dns", "tcp", "延迟", "网速", "域名", "解析"], non_store: false },
    RawIndex { id: "peripheral-optimize", name_key: "peripheralOptimize.pageTitle", path: "/optimize/peripheral-optimize", icon: "MousePointer2", category: "optimization", keywords: &["外设", "鼠标", "键盘", "peripheral", "mouse", "keyboard", "注册表", "优化", "输入延迟", "Win32PrioritySeparation", "KeyboardDataQueueSize", "MouseDataQueueSize"], non_store: false },
    RawIndex { id: "cpu-scheduler", name_key: "optimization.cpuScheduler.title", path: "/optimize/cpu-scheduler", icon: "Cpu", category: "optimization", keywords: &["CPU", "核心", "调度", "P核", "E核", "亲和性", "affinity", "core", "scheduler", "逻辑处理器", "进程分配"], non_store: false },
    RawIndex { id: "time-sync", name_key: "sidebar.timeSync", path: "/time-sync", icon: "Clock", category: "builtin-tool", keywords: &["时间校准", "校时", "时间", "校准", "系统时间", "ntp", "时间服务器", "同步", "时钟", "clock", "time", "sync", "校表", "对时"], non_store: false },
    RawIndex { id: "download-accelerator", name_key: "sidebar.downloadAccelerator", path: "/download-accelerator", icon: "Download", category: "builtin-tool", keywords: &["下载加速", "多线程下载", "下载器", "分段下载", "满速", "下载", "download", "accelerator", "idm", "多线程"], non_store: false },
    RawIndex { id: "screen-test", name_key: "sidebar.screenTest", path: "/screen-test", icon: "ScanLine", category: "builtin-tool", keywords: &["屏幕检测", "显示器", "坏点", "亮点", "响应时间", "刷新率", "拖影", "漏光", "均匀性", "色带", "screen test", "dead pixel", "refresh rate", "ghosting", "monitor"], non_store: false },
    RawIndex { id: "bsod-log", name_key: "sidebar.bsodLog", path: "/bsod-log", icon: "ScrollText", category: "builtin-tool", keywords: &["蓝屏", "蓝屏日志", "蓝屏代码", "bsod", "崩溃", "死机", "宕机", "bugcheck", "minidump", "转储", "dmp", "whea", "kernel power", "意外关机", "系统错误", "crash"], non_store: false },
];

fn third_party_icon_name(tool_id: &str) -> &'static str {
    match tool_id {
        "memreduct" => "Zap",
        "windows-core-optimizer" => "Cpu",
        "optimizer" => "TrendingUp",
        "cpu-z" => "Cpu",
        "gpu-z" => "Monitor",
        "gamepp" => "Bot",
        "fxsound" => "Volume2",
        "process-lasso" => "Cpu",
        "hwinfo" => "Cpu",
        "crystaldiskinfo" => "HardDrive",
        "core-temp" => "Thermometer",
        "aida64" => "Activity",
        "ddu" => "Eraser",
        "lossless-scaling" => "Scaling",
        "everything" => "Search",
        "dismpp" => "Settings2",
        "snipaste" => "Scissors",
        "powertoys" => "Boxes",
        "wiztree" => "PieChart",
        "7zip" => "Archive",
        "watt-toolkit" => "Rocket",
        "trafficmonitor" => "Gauge",
        "rtss" => "LineChart",
        "playnite" => "Gamepad2",
        _ => "Wrench",
    }
}

fn all_search_items(store_build: bool, tools: &[serde_json::Value]) -> Vec<SearchItem> {
    let mut out = Vec::new();
    for r in SEARCH_INDEX {
        if r.non_store && store_build {
            continue;
        }
        out.push(SearchItem {
            id: r.id.to_string(),
            name_key: r.name_key.to_string(),
            path: r.path.to_string(),
            icon_name: r.icon,
            category: r.category,
            keywords: r.keywords.iter().map(|k| k.to_string()).collect(),
            run_tool: false,
            tool_id: None,
        });
    }
    if !store_build {
        for t in tools {
            let id = t.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if id.is_empty() {
                continue;
            }
            let name = t.get("name").and_then(|v| v.as_str()).unwrap_or(&id).to_string();
            let desc = t.get("description").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let cat = t.get("category").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let icon_name = third_party_icon_name(&id);
            out.push(SearchItem {
                id: id.clone(),
                name_key: format!("tools.tools.{id}"),
                path: "/tools".to_string(),
                icon_name,
                category: "thirdparty-tool",
                keywords: vec![name, desc, cat],
                run_tool: true,
                tool_id: Some(id),
            });
        }
    }
    out
}

fn display_name(item: &SearchItem) -> String {
    if crate::i18n::get_raw(&item.name_key).is_some() {
        t(&item.name_key)
    } else if item.run_tool {
        item.keywords.first().cloned().unwrap_or_else(|| item.id.clone())
    } else {
        t(&item.name_key)
    }
}

fn compute_results(store_build: bool, tools: &[serde_json::Value], query: &str) -> (Vec<(&'static str, Vec<SearchItem>)>, Vec<SearchItem>) {
    let q = query.trim().to_lowercase();
    let mut flat = Vec::new();
    let mut groups: Vec<(&'static str, Vec<SearchItem>)> = Vec::new();
    if q.is_empty() {
        return (groups, flat);
    }

    let all = all_search_items(store_build, tools);
    for &cat in CATEGORY_ORDER {
        let mut cat_items: Vec<SearchItem> = Vec::new();
        for item in &all {
            if item.category != cat {
                continue;
            }
            let name_l = display_name(item).to_lowercase();
            let mut matched = name_l.contains(&q);
            if !matched {
                for kw in &item.keywords {
                    if kw.to_lowercase().contains(&q) {
                        matched = true;
                        break;
                    }
                }
            }
            if matched {
                cat_items.push(item.clone());
            }
        }
        if !cat_items.is_empty() {
            flat.extend(cat_items.iter().cloned());
            groups.push((cat, cat_items));
        }
    }
    (groups, flat)
}

fn is_ctrl_k(ev: &KeyEvent) -> bool {
    if !(ev.mods.cmd || ev.mods.ctrl) || ev.mods.alt {
        return false;
    }
    match &ev.key {
        Key::Text(t) => t.eq_ignore_ascii_case("k"),
        Key::Command(c) => *c == 'k',
        _ => false,
    }
}

fn run_selection(s: &mut AppState, tx: &mut Tx, item: &SearchItem) {
    if item.run_tool {
        if let Some(tool_id) = &item.tool_id {
            crate::api::spawn_call("shell.run_tool", "run_tool", serde_json::json!({ "toolId": tool_id }));
        }
    } else {
        s.navigate(&item.path);
        tx.scroll_to_instant("app-main-scroll", 0.0, 0.0);
    }
    close_search(s, tx);
}

/// Shared keyboard logic for GlobalSearch; returns true if the key was consumed.
pub fn handle_key(s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    if is_ctrl_k(ev) {
        open_search(s, tx);
        return true;
    }
    if !is_open() {
        return false;
    }

    match &ev.key {
        Key::Escape if !ev.mods.ctrl && !ev.mods.alt && !ev.mods.cmd && !ev.mods.logo => {
            close_search(s, tx);
            true
        }
        Key::Down => {
            with_ui_mut(|u| {
                if u.search_flat_len > 0 {
                    u.search_selected = (u.search_selected + 1).min(u.search_flat_len - 1);
                }
            });
            let sel = with_ui(|u| u.search_selected);
            tx.scroll_into_view(format!("gs-item-{sel}"));
            true
        }
        Key::Up => {
            with_ui_mut(|u| {
                u.search_selected = u.search_selected.saturating_sub(1);
            });
            let sel = with_ui(|u| u.search_selected);
            tx.scroll_into_view(format!("gs-item-{sel}"));
            true
        }
        Key::Enter if !ev.mods.ctrl && !ev.mods.alt && !ev.mods.cmd => {
            let (sel, tools) = with_ui(|u| (u.search_selected, u.thirdparty_tools.clone()));
            let q = edit_text();
            let sb = s.ctx.store_build();
            let (_, flat) = compute_results(sb, &tools, &q);
            if let Some(item) = flat.get(sel).cloned() {
                run_selection(s, tx, &item);
                true
            } else {
                false
            }
        }
        _ => false,
    }
}

fn kbd_caps(label: &str, bg: Color, fg: Color) -> El {
    row()
        .px(4.0)
        .py(2.0)
        .radius(12.0).continuous_corners()
        .fill(bg)
        .items_center()
        .transition(rune::Transition::none())
        .child(text(label.to_string()).font(ts(10.0, 700.0)).color(fg))
}

pub fn bar_view(s: &AppState) -> El {
    let pal = s.pal();
    let dark = pal.dark;
    let glass_on = s.glass_on;
    let pill_h = crate::shell::TITLE_PILL_H;
    let effective_blur = if glass_on { s.glass_blur.max(0.0) } else { 0.0 };

    let is_open_now = is_open();

    let input_bg = if glass_on {
        if dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.25) }
    } else if dark {
        rgba(17, 17, 17, 0.95)
    } else {
        rgba(255, 255, 255, 0.9)
    };
    let input_border = if glass_on {
        if dark { rgba(255, 255, 255, 0.5) } else { rgba(255, 255, 255, 0.8) }
    } else if dark {
        rgba(51, 51, 51, 0.5)
    } else {
        rgba(200, 200, 200, 0.3)
    };
    let text_color = if dark { hex(0xFFFFFF) } else { hex(0x2D3748) }; // gray.700 / #ffffff
    let placeholder_color = if dark { hex(0xA0AEC0) } else { hex(0x718096) }; // gray.400 / gray.500
    let kbd_bg = if dark { hex(0x2D3748) } else { hex(0xEDF2F7) };

    let edit = edit_snapshot();
    let focused = edit.focused;
    let border_c = if focused { pal.accent } else { input_border };

    let input_field = text_input(&edit, ts(14.0, 400.0))
        .key(SEARCH_INPUT_KEY)
        .placeholder(t("search.placeholder"), placeholder_color)
        .color(text_color)
        .on_edit(search_edit_access)
        .single_line()
        .align_y(rune::Align::Center)
        .w_full()
        .h(pill_h)
        .pl(32.0)
        .pr(60.0)
        .fill(Color::TRANSPARENT)
        .no_focus_ring()
        .on_focus_change(|s: &mut AppState, f: bool, tx: &mut Tx| {
            if f && !is_open() {
                open_search(s, tx);
            }
        })
        .on_input_key(|s: &mut AppState, ev: &KeyEvent, tx: &mut Tx| handle_key(s, ev, tx));

    // Trigger box: single full-round surface; focus thickens the same border instead of adding a ring.
    let glow_ring = glass_on && !focused;
    let mut trigger_box = row()
        .w(180.0)
        .h(pill_h)
        .radius(999.0)
        .items_center()
        .fill(input_bg)
        .no_window_drag();
    if !glow_ring {
        trigger_box = trigger_box.border(if focused { 2.0 } else { 1.0 }, border_c);
    }

    if glass_on && effective_blur > 0.0 {
        trigger_box = trigger_box.backdrop_blur(BackdropBlur::new(effective_blur.max(0.5)).saturate(1.0));
    }

    trigger_box = trigger_box
        .on_press(|s: &mut AppState, tx: &mut Tx| open_search(s, tx))
        .child(
            el()
                .size(180.0, pill_h)
                .child(input_field)
                .child(
                    el()
                        .pin(Some(10.0), Some((pill_h - 16.0) * 0.5), None, None)
                        .size(16.0, 16.0)
                        .center()
                        .inert()
                        .child(icon(&icons::Search, 16.0).color(placeholder_color)),
                )
                .child(
                    row()
                        .pin(None, Some(0.0), Some(12.0), None)
                        .h(pill_h)
                        .items_center()
                        .gap(4.0)
                        .inert()
                        .instant_changes()
                        .transition(rune::Transition::none())
                        .child(if !is_open_now { kbd_caps("Ctrl", kbd_bg, text_color) } else { el().size(0.0, 0.0) })
                        .child(if !is_open_now { kbd_caps("K", kbd_bg, text_color) } else { el().size(0.0, 0.0) }),
                ),
        );
    if glow_ring {
        trigger_box = trigger_box.child(glass::glow_border_overlay_round(999.0, glass::glow_ring_color(&pal), 1.5));
    }

    let root = el()
        .size(180.0, pill_h)
        .key(SEARCH_TRIGGER_KEY)
        .no_window_drag()
        .child(trigger_box);
    root
}

/// Shell-level search surface: pinned trigger + open dropdown/scrim, mounted by `main_layout`
/// directly (outside the memoized title bar) so search typing rebuilds only this slot and never
/// remounts/fades the title bar or its glass.
pub fn shell_view(s: &AppState) -> El {
    let (visible, top, page_fs) = with_ui(|u| (u.search_bar_visible, u.nav_position == "top", u.page_fs));
    let mut wrap = el()
        .key("global-search-shell")
        .pin(Some(0.0), Some(0.0), None, None)
        .size(0.0, 0.0);
    if !visible || page_fs {
        return wrap;
    }
    let x = if top { 32.0 } else { 128.0 };
    let y = (48.0 - crate::shell::TITLE_PILL_H) * 0.5;
    wrap = wrap.child(bar_view(s).pin(Some(x), Some(y), None, None));
    if is_open() {
        if let Some((scrim, dropdown)) = overlay_parts(s) {
            wrap = wrap.child(scrim).child(dropdown);
        }
    }
    wrap
}

fn overlay_parts(s: &AppState) -> Option<(El, El)> {
    let pal = s.pal();
    let dark = pal.dark;
    let glass_on = s.glass_on;
    let effective_blur = if glass_on { s.glass_blur.max(0.0) } else { 0.0 };
    let selected_idx = with_ui(|u| u.search_selected);
    let debounced_query = with_ui(|u| u.debounced_query.clone());
    let edit = edit_snapshot();

    let input_bg = if glass_on {
        if dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.25) }
    } else if dark {
        rgba(17, 17, 17, 0.95)
    } else {
        rgba(255, 255, 255, 0.9)
    };
    let input_border = if glass_on {
        if dark { rgba(255, 255, 255, 0.5) } else { rgba(255, 255, 255, 0.8) }
    } else if dark {
        rgba(51, 51, 51, 0.5)
    } else {
        rgba(200, 200, 200, 0.3)
    };
    let text_color = if dark { hex(0xFFFFFF) } else { hex(0x2D3748) };
    let result_item_hover_bg = if dark { hex(0x2D3748) } else { hex(0xEDF2F7) };
    let category_color = if dark { hex(0xA0AEC0) } else { hex(0x718096) };
    let no_result_color = if dark { hex(0x718096) } else { hex(0xA0AEC0) };

    let store_build = s.ctx.store_build();
    let tools = with_ui(|u| u.thirdparty_tools.clone());
    // Use live query for display matching (debounced by 150ms in poll; also reflect immediate trim state).
    let query = if debounced_query.trim().is_empty() { edit.text.clone() } else { debounced_query.clone() };
    let (groups, flat) = if edit.text.trim().is_empty() {
        compute_results(store_build, &tools, "")
    } else if query.trim().is_empty() {
        compute_results(store_build, &tools, &edit.text)
    } else {
        compute_results(store_build, &tools, &query)
    };
    let total = flat.len();
    with_ui_mut(|u| {
        u.search_flat_len = total;
    });
    let sel_idx = selected_idx.min(total.saturating_sub(1));

    // Outside-press scrim (below dropdown, associated with trigger anchor).
    let scrim = crate::ui::popover_backdrop()
        .key("global-search-scrim")
        .fill(rgba(0, 0, 0, 0.0))
        .anchored_backdrop(SEARCH_TRIGGER_KEY)
        .on_press(|s: &mut AppState, tx: &mut Tx| close_search(s, tx))
        .transition(rune::Transition::none())
        .raise();

    let mut list_inner = col().w_full();

    if total == 0 {
        let empty_label = if !edit.text.trim().is_empty() {
            t("search.noResults")
        } else {
            let raw = t("search.typeToSearch");
            if raw == "search.typeToSearch" || raw.trim().is_empty() {
                "输入关键词搜索...".to_string()
            } else {
                raw
            }
        };
        list_inner = list_inner.child(
            text(empty_label)
                .font(ts(14.0, 400.0))
                .color(no_result_color)
                .px(16.0)
                .py(12.0)
                .w_full()
                .align(Align::Center)
                .wrap(),
        );
    } else {
        let mut outer_vstack = col().w_full().gap(4.0);
        let mut global_idx = 0usize;
        for (cat, items) in groups {
            let mut cat_col = col().w_full();
            cat_col = cat_col.child(
                text(t(category_label_key(cat)).to_uppercase())
                    .font(ts(12.0, 500.0))
                    .color(category_color)
                    .px(16.0)
                    .py(4.0)
                    .w_full(),
            );
            for item in items {
                let this_idx = global_idx;
                let is_sel = this_idx == sel_idx;
                global_idx += 1;

                let fg = if is_sel { pal.accent_fg } else { text_color };
                let bg = if is_sel { pal.accent } else { Color::TRANSPARENT };
                let item_hover_bg = if is_sel { pal.accent } else { result_item_hover_bg };
                let name = display_name(&item);
                let ic_name = item.icon_name;

                let ic_el = if ic_name == "DotnetLogo" {
                    el()
                        .size(16.0, 16.0)
                        .center()
                        .child(crate::comp::dotnet_logo::dotnet_logo(16.0, s))
                } else {
                    let base = match icons::by_name(ic_name) {
                        Some(ic) => icon(ic, 16.0),
                        None => icon(&icons::Wrench, 16.0),
                    };
                    base.color(fg)
                };

                let item_for_click = item.clone();
                let row_el = row()
                    .key(format!("gs-item-{this_idx}"))
                    .mx(8.0)
                    .px(12.0)
                    .py(8.0)
                    .radius(16.0)
                    .continuous_corners()
                    .items_center()
                    .gap(12.0)
                    .fill(bg)
                    .hover(item_hover_bg)
                    .motion(rune::Spring::new(0.15, 0.0))
                    .on_hover_change(move |_s: &mut AppState, h: bool, _tx: &mut Tx| {
                        if h {
                            with_ui_mut(|u| {
                                u.search_selected = this_idx;
                            });
                        }
                    })
                    .on_press(move |s: &mut AppState, tx: &mut Tx| {
                        run_selection(s, tx, &item_for_click);
                    })
                    .child(ic_el)
                    .child(text(name).font(ts(14.0, 500.0)).color(fg).shrink().truncate());

                cat_col = cat_col.child(row_el);
            }
            outer_vstack = outer_vstack.child(cat_col);
        }
        list_inner = list_inner.child(outer_vstack);
    }

    let scroll_list = col()
        .key("global-search-scroll")
        .w_full()
        .max_h(384.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(list_inner);

    // Glass surface mounts at once (no fade/offset so its backdrop blur is crisp from frame 1);
    // only the content inside fades in place (old Chakra search-dropdown look, no upward slide).
    let content = col()
        .w_full()
        .py(8.0)
        .transition(rune::Transition::opacity())
        .child(scroll_list);

    let mut card = col()
        .key("global-search-dropdown")
        .w(320.0)
        .max_h(400.0)
        .radius(24.0)
        .continuous_corners()
        .fill(input_bg)
        .box_shadow(Shadow { x: 0.0, y: 25.0, blur: 50.0, spread: -12.0, color: rgba(0, 0, 0, 0.25), inset: false })
        .child(content);

    if glass_on {
        card = card
            .backdrop_blur(BackdropBlur::new(effective_blur.max(0.5)).saturate(1.0))
            .child(glass::glow_border_overlay(24.0, if dark { rgba(255, 255, 255, 0.5) } else { rgba(255, 255, 255, 0.8) }, 1.5));
    } else {
        card = card.border(1.0, input_border);
    }

    let dropdown = card
        .anchored_fit(SEARCH_TRIGGER_KEY, Side::Bottom, Align::Start, 8.0)
        .anchored_round()
        .frame_motion(rune::Anim::INSTANT)
        .transition(rune::Transition::none())
        .raise();

    Some((scrim, dropdown))
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;

    let store_build = s.ctx.store_build();
    let request_tools = with_ui_mut(|u| {
        if !u.tools_requested && !store_build {
            u.tools_requested = true;
            true
        } else {
            false
        }
    });
    if request_tools {
        crate::api::spawn_call("shell.get_thirdparty_tools", "get_thirdparty_tools", serde_json::json!({}));
    }

    if let Some(res) = s.take_query("shell.get_thirdparty_tools") {
        if let Ok(v) = res {
            if let Some(arr) = v.as_array() {
                with_ui_mut(|u| {
                    u.thirdparty_tools = arr.clone();
                });
                changed = true;
            }
        }
    }

    if let Some(res) = s.take_query("shell.run_tool") {
        if let Err(e) = res {
            let msg = format!("{}: {}", t("tools.messages.runFailed"), e);
            s.toast("error", msg);
        }
        changed = true;
    }

    // Debounce 150ms like global-search.tsx `debounceTimerRef`.
    let cur_q = edit_text();
    let mut wake_needed = false;
    with_ui_mut(|u| {
        if cur_q != u.query_live {
            u.query_live = cur_q.clone();
            u.query_changed_at = now;
        }
        if u.query_live != u.debounced_query {
            if now - u.query_changed_at >= 0.15 {
                u.debounced_query = u.query_live.clone();
                u.search_selected = 0;
                changed = true;
            } else {
                wake_needed = true;
            }
        }
        // Clear query 240ms after dropdown closes (React lines 142-146).
        if !u.search_open && now - u.search_closed_at >= 0.24 && !u.query_live.is_empty() {
            clear_edit();
            u.query_live.clear();
            u.debounced_query.clear();
            u.search_selected = 0;
            changed = true;
        }
    });

    if wake_needed || is_open() {
        tx.wake_after(Duration::from_millis(40));
    }

    changed
}
