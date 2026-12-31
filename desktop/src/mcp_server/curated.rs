use serde_json::{json, Value};

use super::catalog::{HighLevelSpec, SafetyTier};
use super::ui_bridge::{self, MusicOp, UiAction, WindowOp};

pub static HIGH_LEVEL_SPECS: &[HighLevelSpec] = &[
    HighLevelSpec {
        name: "ui_get_state",
        group: "ui",
        tier: SafetyTier::ReadOnly,
        policy_key: "ui_get_state",
        desc: "获取当前界面状态（路由、主题、毛玻璃、设置分区、窗口与音乐播放摘要）",
        schema_json: r##"{"type":"object","properties":{}}"##,
    },
    HighLevelSpec {
        name: "ui_navigate",
        group: "ui",
        tier: SafetyTier::LightControl,
        policy_key: "ui_navigate",
        desc: "切换界面路由（如 /music、/settings?section=mcp），可选同时显示主窗口",
        schema_json: r##"{"type":"object","properties":{"path":{"type":"string","description":"目标内部路由路径，必须以 / 开头，支持带 query（如 /settings?section=mcp）"},"show_window":{"type":"boolean","description":"是否同时显示并还原主窗口（默认 false）"}},"required":["path"]}"##,
    },
    HighLevelSpec {
        name: "ui_back",
        group: "ui",
        tier: SafetyTier::LightControl,
        policy_key: "ui_back",
        desc: "界面返回上一页（浏览器后退式导航回退）",
        schema_json: r##"{"type":"object","properties":{}}"##,
    },
    HighLevelSpec {
        name: "ui_open_settings_section",
        group: "ui",
        tier: SafetyTier::LightControl,
        policy_key: "ui_open_settings_section",
        desc: "打开设置页并定位到指定设置分区",
        schema_json: r##"{"type":"object","properties":{"section":{"type":"string","description":"设置分区 id","enum":["general","appearance","advanced","hotkeys","network","mcp","sponsor","about"]}},"required":["section"]}"##,
    },
    HighLevelSpec {
        name: "ui_set_theme",
        group: "ui",
        tier: SafetyTier::LightControl,
        policy_key: "ui_set_theme",
        desc: "切换应用主题模式（深色/浅色/跟随系统）",
        schema_json: r##"{"type":"object","properties":{"mode":{"type":"string","description":"主题模式：dark 深色、light 浅色、system 跟随系统","enum":["dark","light","system"]}},"required":["mode"]}"##,
    },
    HighLevelSpec {
        name: "ui_set_accent",
        group: "ui",
        tier: SafetyTier::LightControl,
        policy_key: "ui_set_accent",
        desc: "设置应用主题强调色（RGB 十六进制颜色）",
        schema_json: r##"{"type":"object","properties":{"hex":{"type":"string","description":"主题强调色，格式 #RRGGBB（也兼容不带 # 的 6 位十六进制）"}},"required":["hex"]}"##,
    },
    HighLevelSpec {
        name: "ui_set_glass",
        group: "ui",
        tier: SafetyTier::LightControl,
        policy_key: "ui_set_glass",
        desc: "设置毛玻璃/液态玻璃开关与背景模糊程度（两个参数均可选，按需更新）",
        schema_json: r##"{"type":"object","properties":{"enabled":{"type":"boolean","description":"是否开启毛玻璃/液态玻璃效果（可选，不传则不修改）"},"blur":{"type":"number","description":"背景模糊半径（0..=40，可选，不传则不修改）","minimum":0,"maximum":40}}}"##,
    },
    HighLevelSpec {
        name: "ui_toast",
        group: "ui",
        tier: SafetyTier::LightControl,
        policy_key: "ui_toast",
        desc: "在界面上弹出一条 Toast 通知提示",
        schema_json: r##"{"type":"object","properties":{"message":{"type":"string","description":"通知文本内容（非空，最长保留 300 字符）"},"kind":{"type":"string","description":"通知样式类型（默认 info）","enum":["info","success","warning","error"]}},"required":["message"]}"##,
    },
    HighLevelSpec {
        name: "ui_list_windows",
        group: "ui",
        tier: SafetyTier::ReadOnly,
        policy_key: "ui_list_windows",
        desc: "列出当前宿主已注册的窗口信息（label、可见性、最小化状态、是否主窗口）",
        schema_json: r##"{"type":"object","properties":{}}"##,
    },
    HighLevelSpec {
        name: "ui_show_main_window",
        group: "ui",
        tier: SafetyTier::LightControl,
        policy_key: "ui_show_main_window",
        desc: "显示、还原并聚焦主窗口（直调后端不过 UI 队列；主窗句柄不存在时自动重建主窗）",
        schema_json: r##"{"type":"object","properties":{}}"##,
    },
    HighLevelSpec {
        name: "ui_hide_main_window",
        group: "ui",
        tier: SafetyTier::LightControl,
        policy_key: "ui_hide_main_window",
        desc: "将主窗口隐藏到系统托盘（不退出应用；直调后端不过 UI 队列）",
        schema_json: r##"{"type":"object","properties":{}}"##,
    },
    HighLevelSpec {
        name: "ui_window_action",
        group: "ui",
        tier: SafetyTier::LightControl,
        policy_key: "ui_window_action",
        desc: "对白名单内的指定窗口执行显隐/聚焦/最大化等操作；关闭桌面歌词或悬浮框请优先用对应业务命令保持状态同步",
        schema_json: r##"{"type":"object","properties":{"label":{"type":"string","description":"目标窗口 label（白名单内）","enum":["main","desktop-lyrics","dynamic-island","vertical-overlay","overlay-native","mood","sensor-monitor"]},"action":{"type":"string","description":"窗口操作类型（不含 close，关闭请用 ui_close_window）","enum":["show","hide","focus","minimize","maximize","unmaximize"]}},"required":["label","action"]}"##,
    },
    HighLevelSpec {
        name: "ui_close_window",
        group: "ui",
        tier: SafetyTier::LightControl,
        policy_key: "ui_close_window",
        desc: "关闭指定子窗口（仅允许 mood、sensor-monitor；主窗隐藏请用 ui_hide_main_window，桌面歌词请用 music_desktop_lyrics）",
        schema_json: r##"{"type":"object","properties":{"label":{"type":"string","description":"要关闭的子窗口 label（仅允许 mood 或 sensor-monitor）","enum":["mood","sensor-monitor"]}},"required":["label"]}"##,
    },
    HighLevelSpec {
        name: "ui_open_url",
        group: "ui",
        tier: SafetyTier::LightControl,
        policy_key: "downloader::open_system_browser",
        desc: "调用系统默认浏览器打开 http/https 链接（与后端 open_system_browser 共享单项开关；拒绝 file 等其它协议）",
        schema_json: r##"{"type":"object","properties":{"url":{"type":"string","description":"要在系统浏览器打开的网址，必须以 http:// 或 https:// 开头"}},"required":["url"]}"##,
    },
    HighLevelSpec {
        name: "music_get_queue",
        group: "music",
        tier: SafetyTier::ReadOnly,
        policy_key: "music_get_queue",
        desc: "分页读取软件内音乐播放队列与当前播放索引",
        schema_json: r##"{"type":"object","properties":{"offset":{"type":"integer","description":"起始下标（默认 0，>=0）","minimum":0},"limit":{"type":"integer","description":"返回条数（默认 100，范围 1..=500）","minimum":1,"maximum":500}}}"##,
    },
    HighLevelSpec {
        name: "music_get_now_playing",
        group: "music",
        tier: SafetyTier::ReadOnly,
        policy_key: "music_get_now_playing",
        desc: "获取当前正在播放的音乐状态快照（来源、标题、歌手、播放进度、时长、播放状态等，不含封面 URL）",
        schema_json: r##"{"type":"object","properties":{}}"##,
    },
    HighLevelSpec {
        name: "music_search_songs",
        group: "music",
        tier: SafetyTier::ReadOnly,
        policy_key: "music_search_songs",
        desc: "搜索指定音乐平台的歌曲，返回 {provider, count, items}（items 为歌曲对象数组，每项均已规范 provider 字段）",
        schema_json: r##"{"type":"object","properties":{"keywords":{"type":"string","description":"搜索关键词（非空字符串）"},"provider":{"type":"string","description":"音乐平台（默认 netease）","enum":["netease","kugou","kugou_concept","qqmusic","migu","qishui"]},"limit":{"type":"integer","description":"返回条数（默认 20，范围 1..=50）","minimum":1,"maximum":50}},"required":["keywords"]}"##,
    },
    HighLevelSpec {
        name: "music_play_song",
        group: "music",
        tier: SafetyTier::LightControl,
        policy_key: "music_play_song",
        desc: "播放歌曲（三选一，优先级 song > keywords > id）：传完整 song 对象、按 keywords 搜索后播放第 index 条并以其构建队列、或按 id 直接播放；音质由播放器当前设置决定",
        schema_json: r##"{"type":"object","properties":{"song":{"type":"object","description":"完整歌曲对象（含 id、provider、name、artist 等字段，优先级最高）"},"keywords":{"type":"string","description":"搜索关键词（未传 song 时按关键词搜索后播放）"},"id":{"type":"string","description":"歌曲 ID（未传 song 和 keywords 时按 ID 构造歌曲播放）"},"name":{"type":"string","description":"歌曲名称（配合 id 使用，可选）"},"artist":{"type":"string","description":"歌手名称（配合 id 使用，可选）"},"provider":{"type":"string","description":"音乐平台（配合 keywords/id 使用，默认 netease）","enum":["netease","kugou","kugou_concept","qqmusic","migu","qishui"]},"index":{"type":"integer","description":"配合 keywords 时播放搜索结果中的下标（从 0 开始，默认 0）","minimum":0},"quality":{"type":"string","description":"音质偏好提示（可选；实际音质由播放器当前设置决定）"}}}"##,
    },
    HighLevelSpec {
        name: "music_play_queue_index",
        group: "music",
        tier: SafetyTier::LightControl,
        policy_key: "music_play_queue_index",
        desc: "播放当前播放队列中指定下标的歌曲",
        schema_json: r##"{"type":"object","properties":{"index":{"type":"integer","description":"播放队列中的歌曲下标（从 0 开始，>=0）","minimum":0}},"required":["index"]}"##,
    },
    HighLevelSpec {
        name: "music_queue_add",
        group: "music",
        tier: SafetyTier::LightControl,
        policy_key: "music_queue_add",
        desc: "向播放队列末尾追加歌曲（自动去重与数量上限；空 provider 由播放器补当前播放源）",
        schema_json: r##"{"type":"object","properties":{"songs":{"type":"array","description":"要追加的歌曲对象数组（每项为歌曲 JSON 对象）","items":{"type":"object"}}},"required":["songs"]}"##,
    },
    HighLevelSpec {
        name: "music_queue_remove",
        group: "music",
        tier: SafetyTier::LightControl,
        policy_key: "music_queue_remove",
        desc: "从播放队列中移除指定下标的歌曲（若移除的是当前播放项会自动切到相邻歌曲）",
        schema_json: r##"{"type":"object","properties":{"index":{"type":"integer","description":"要移除的歌曲在播放队列中的下标（从 0 开始）","minimum":0}},"required":["index"]}"##,
    },
    HighLevelSpec {
        name: "music_queue_reorder",
        group: "music",
        tier: SafetyTier::LightControl,
        policy_key: "music_queue_reorder",
        desc: "调整播放队列顺序，将 from 下标的歌曲移动到 to 下标位置",
        schema_json: r##"{"type":"object","properties":{"from":{"type":"integer","description":"原歌曲下标（从 0 开始）","minimum":0},"to":{"type":"integer","description":"目标位置下标（从 0 开始）","minimum":0}},"required":["from","to"]}"##,
    },
    HighLevelSpec {
        name: "music_queue_clear",
        group: "music",
        tier: SafetyTier::LightControl,
        policy_key: "music_queue_clear",
        desc: "清空播放队列（保留当前正在播放的一首歌曲）",
        schema_json: r##"{"type":"object","properties":{}}"##,
    },
    HighLevelSpec {
        name: "music_playback_control",
        group: "music",
        tier: SafetyTier::LightControl,
        policy_key: "music_playback_control",
        desc: "控制音乐播放（播放/暂停/切歌/进度跳转）：source=app 走软件内播放器且 play/pause 幂等；source=external 走外部播放器媒体会话（play/pause 映射为切换并做状态幂等跳过，seek 用 position_ms）",
        schema_json: r##"{"type":"object","properties":{"action":{"type":"string","description":"播放控制动作：toggle 切换、play 播放、pause 暂停、next 下一首、prev 上一首、seek 跳转进度","enum":["toggle","play","pause","next","prev","seek"]},"position_ms":{"type":"integer","description":"目标播放进度（毫秒，>=0；action=seek 时必填）","minimum":0},"source":{"type":"string","description":"目标播放器来源（默认 auto：当前外部音乐播放则 external，否则 app）","enum":["auto","app","external"]}},"required":["action"]}"##,
    },
    HighLevelSpec {
        name: "music_set_volume",
        group: "music",
        tier: SafetyTier::LightControl,
        policy_key: "music_set_volume",
        desc: "设置软件内播放器音量（0..=1，非系统音量；调系统音量请用 system_set_volume）",
        schema_json: r##"{"type":"object","properties":{"volume":{"type":"number","description":"播放器音量，范围 0..=1（如 0.5 表示 50%）","minimum":0,"maximum":1}},"required":["volume"]}"##,
    },
    HighLevelSpec {
        name: "music_set_play_mode",
        group: "music",
        tier: SafetyTier::LightControl,
        policy_key: "music_set_play_mode",
        desc: "设置或循环切换软件内播放模式（list 列表循环 / heartbeat 心动 / shuffle 随机 / one 单曲循环）",
        schema_json: r##"{"type":"object","properties":{"mode":{"type":"string","description":"目标播放模式；省略则按顺序循环切换模式","enum":["list","heartbeat","shuffle","one"]}}}"##,
    },
    HighLevelSpec {
        name: "music_like_song",
        group: "music",
        tier: SafetyTier::SystemWrite,
        policy_key: "music_like_song",
        desc: "设置或切换歌曲的红心收藏状态（写云端账号收藏数据；仅在目标状态与当前不同时实际修改）",
        schema_json: r##"{"type":"object","properties":{"song_id":{"type":"string","description":"歌曲 ID（非空字符串）"},"like":{"type":"boolean","description":"true 设为喜欢，false 取消喜欢；省略则切换当前喜欢状态"}},"required":["song_id"]}"##,
    },
    HighLevelSpec {
        name: "music_desktop_lyrics",
        group: "music",
        tier: SafetyTier::LightControl,
        policy_key: "music_desktop_lyrics",
        desc: "控制桌面歌词窗口的显示、隐藏、锁定或切换显隐（窗口与内部状态同步）",
        schema_json: r##"{"type":"object","properties":{"visible":{"type":"boolean","description":"是否显示桌面歌词窗口（可选）"},"locked":{"type":"boolean","description":"是否锁定桌面歌词（可选）"},"action":{"type":"string","description":"传 toggle 表示切换桌面歌词显隐（可选）","enum":["toggle"]}}}"##,
    },
    HighLevelSpec {
        name: "music_set_source",
        group: "music",
        tier: SafetyTier::LightControl,
        policy_key: "music_set_source",
        desc: "切换软件内音乐播放器的音乐平台来源（后续点歌、歌单与推荐均按新平台）",
        schema_json: r##"{"type":"object","properties":{"provider":{"type":"string","description":"目标音乐平台 id","enum":["netease","kugou","kugou_concept","qqmusic","migu","qishui"]}},"required":["provider"]}"##,
    },
    HighLevelSpec {
        name: "system_get_volume",
        group: "audio",
        tier: SafetyTier::ReadOnly,
        policy_key: "system_get_volume",
        desc: "读取 Windows 系统主音量百分比（返回 {percent: 0..100}）",
        schema_json: r##"{"type":"object","properties":{}}"##,
    },
    HighLevelSpec {
        name: "system_set_volume",
        group: "audio",
        tier: SafetyTier::LightControl,
        policy_key: "system_set_volume",
        desc: "设置 Windows 系统主音量百分比（0..100）",
        schema_json: r##"{"type":"object","properties":{"percent":{"type":"number","description":"系统主音量百分比，范围 0..100","minimum":0,"maximum":100}},"required":["percent"]}"##,
    },
    HighLevelSpec {
        name: "epic_free_list",
        group: "game",
        tier: SafetyTier::ReadOnly,
        policy_key: "epic_free_list",
        desc: "获取 Epic Games 当前免费游戏列表（含领取链接；领取需用 ui_open_url 在浏览器打开链接完成，本工具不虚构自动领取）",
        schema_json: r##"{"type":"object","properties":{}}"##,
    },
    HighLevelSpec {
        name: "system_quick_status",
        group: "system",
        tier: SafetyTier::ReadOnly,
        policy_key: "system_quick_status",
        desc: "聚合只读运行状态快照（内存状态、当前电源计划、悬浮框是否开启、准心是否开启、网站加速状态、游戏联机状态与 MCP 服务状态，不含 Token 等敏感信息）",
        schema_json: r##"{"type":"object","properties":{}}"##,
    },
];

pub static DESTRUCTIVE_IMPACT: &[(&str, &str)] = &[
    ("tray::exit_app", "立即退出整个 NexBox 应用（所有窗口、悬浮框、后台任务与 MCP 服务都会终止），未保存的临时状态将丢失"),
    ("advanced::restart_app", "立即重启整个 NexBox 应用，当前所有窗口与 MCP 连接会中断并短暂不可用，应用随后重新启动"),
    ("downloader::install_update", "立即安装已下载的应用更新并重启 NexBox，当前所有会话与 MCP 连接会中断，重启后新版本才会生效"),
    ("app_manager::uninstall_app", "卸载指定的已安装软件，可能连带删除其本地数据与配置，卸载后通常需重新下载安装包才能恢复"),
    ("audio_eq::uninstall_virtual_audio_driver", "卸载虚拟音频驱动，正在通过该虚拟声卡播放或采集的音频会立即中断，依赖它的音效链路将失效"),
    ("pawnio_driver::uninstall_pawnio_driver", "卸载 PawnIO 底层驱动，卸载后依赖该驱动的硬件监控/控制功能将停止工作直至重新安装驱动"),
    ("steam::uninstall_steam_game", "通过 Steam 卸载指定游戏并删除本地游戏文件（通常数十 GB），下次游玩必须重新下载安装"),
    ("game_tunnel::game_tunnel_uninstall_component", "卸载游戏联机助手组件（联机核心组件），卸载后联机功能不可用且需重新下载安装组件才能使用"),
    ("advanced::clear_data", "清除应用本地数据，相关设置、缓存或用户配置可能被清空，个性化配置需要重新设置"),
    ("downloader::delete_download_file", "从磁盘永久删除指定的已下载文件，删除后无法通过 NexBox 撤销恢复（只能重新下载）"),
    ("steam::delete_steam_account", "删除本地保存的 Steam 账号记录及其关联凭据数据，删除后需重新登录才能再次添加该账号"),
    ("storage_clean::clean_storage_items", "立即清理所选存储项中的文件，文件被删除以释放空间，误清重要目录可能造成数据丢失且不可直接撤销"),
    ("storage_clean::empty_recycle_bin_cmd", "清空 Windows 回收站，回收站内所有文件将被永久抹除且无法再从回收站还原"),
    ("storage_scan::delete_junk_files", "永久删除扫描出的垃圾文件，若误选包含个人文档的目录项可能造成个人文件丢失"),
    ("storage_scan::delete_large_file", "永久删除指定的大文件本体（如视频、镜像、游戏资源包），删除后通常需重新下载或制作"),
    ("ai_tool_cleaner::delete_ai_tool_caches", "删除所选 AI 工具的本地缓存文件（可能包含模型缓存、会话缓存等），删除后下次启动需重新下载或重建缓存"),
    ("music::delete_cover_cache_files", "删除音乐封面本地缓存文件，清理后封面会在下次浏览时重新联网下载加载"),
    ("nvidia_recording::delete_nvidia_recording_video", "永久删除指定的 NVIDIA 录屏视频文件，录像内容删除后不可恢复"),
    ("hardware_report::clear_hardware_data", "清空已采集保存的硬件报告与历史数据记录，清除后历史对比记录不可恢复"),
];

const PROVIDERS: [&str; 6] = ["netease", "kugou", "kugou_concept", "qqmusic", "migu", "qishui"];
const SECTION_IDS: [&str; 8] = ["general", "appearance", "advanced", "hotkeys", "network", "mcp", "sponsor", "about"];

fn ui_timeout() -> u64 {
    super::current_config().ui_timeout_ms.clamp(1_000, 60_000)
}

fn req_str(args: &Value, key: &str) -> Result<String, String> {
    args.get(key)
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .map(str::to_string)
        .ok_or_else(|| format!("参数「{key}」必须是非空字符串"))
}

fn int_arg(args: &Value, key: &str) -> Option<i64> {
    args.get(key).and_then(Value::as_i64)
}

fn non_neg_usize_arg(args: &Value, key: &str) -> Result<usize, String> {
    let v = int_arg(args, key).ok_or_else(|| format!("参数「{key}」必须是整数"))?;
    if v < 0 {
        return Err(format!("参数「{key}」必须 >= 0（当前为 {v}）"));
    }
    Ok(v as usize)
}

fn norm_provider(p: Option<&str>) -> Result<String, String> {
    let p = p.map(str::trim).filter(|s| !s.is_empty()).unwrap_or("netease");
    if PROVIDERS.contains(&p) {
        Ok(p.to_string())
    } else {
        Err(format!("provider「{p}」不支持，必须是 netease/kugou/kugou_concept/qqmusic/migu/qishui 之一"))
    }
}

// UI Song 反序列化要求 provider/id/name/artist/album/cover 六个字段存在且为字符串；数字 id 统一转字符串
fn normalize_song_fields(item: &mut Value, default_provider: &str, fill_provider: bool) {
    let Some(map) = item.as_object_mut() else {
        return;
    };
    for k in ["name", "artist", "album", "cover"] {
        if !map.get(k).map(Value::is_string).unwrap_or(false) {
            let replacement = match map.get(k) {
                Some(n) if n.is_number() => Value::String(n.to_string()),
                _ => Value::String(String::new()),
            };
            map.insert(k.to_string(), replacement);
        }
    }
    if !map.get("id").map(Value::is_string).unwrap_or(false) {
        let replacement = match map.get("id") {
            Some(n) if n.is_number() => Value::String(n.to_string()),
            _ => Value::String(String::new()),
        };
        map.insert("id".to_string(), replacement);
    }
    let has_provider = map
        .get("provider")
        .and_then(Value::as_str)
        .map(|s| !s.trim().is_empty())
        .unwrap_or(false);
    if !has_provider {
        let pv = if fill_provider { default_provider } else { "" };
        map.insert("provider".to_string(), Value::String(pv.to_string()));
    }
    if !map.get("duration").map(Value::is_number).unwrap_or(false) {
        map.insert("duration".to_string(), json!(0));
    }
}

fn extract_songs_array(v: &Value) -> Result<Vec<Value>, String> {
    if let Some(arr) = v.as_array() {
        return Ok(arr.clone());
    }
    if v.is_null() {
        return Ok(Vec::new());
    }
    if let Some(obj) = v.as_object() {
        for k in ["songs", "data", "list", "result", "items"] {
            if let Some(arr) = obj.get(k).and_then(Value::as_array) {
                return Ok(arr.clone());
            }
        }
        for outer in ["data", "result"] {
            if let Some(inner) = obj.get(outer).and_then(Value::as_object) {
                for k in ["songs", "list", "items"] {
                    if let Some(arr) = inner.get(k).and_then(Value::as_array) {
                        return Ok(arr.clone());
                    }
                }
            }
        }
    }
    Err(format!(
        "搜索返回的数据不是可识别的歌曲数组：{}",
        super::util::truncate_chars(&v.to_string(), 200)
    ))
}

async fn search_songs_inner(
    ctx: crate::host::AppContext,
    keywords: &str,
    provider: &str,
    limit: usize,
) -> Result<Vec<Value>, String> {
    let kw = keywords.trim();
    if kw.is_empty() {
        return Err("keywords 不能为空字符串".to_string());
    }
    let limit = limit.clamp(1, 50);
    let (canonical, call_args) = match provider {
        "netease" => ("music_api::music_search", json!({ "keywords": kw, "limit": limit })),
        "kugou" => ("music_api::kugou_search", json!({ "keywords": kw, "limit": limit })),
        "kugou_concept" => (
            "music_api::kugou_search",
            json!({ "keywords": kw, "limit": limit, "provider": "kugou_concept" }),
        ),
        "qqmusic" => ("music_api::qq_search", json!({ "keywords": kw, "limit": limit })),
        "migu" => ("music_api::migu_search", json!({ "keywords": kw, "limit": limit })),
        "qishui" => ("music_api::qishui::qishui_search", json!({ "keywords": kw, "limit": limit })),
        other => {
            return Err(format!(
                "不支持的音乐平台「{other}」，可选 netease/kugou/kugou_concept/qqmusic/migu/qishui"
            ))
        }
    };
    let win = ctx.get_webview_window("main");
    let raw = crate::cmd_bridge::invoke(&ctx, win.as_ref(), canonical, call_args).await?;
    let arr = extract_songs_array(&raw)?;
    let mut out: Vec<Value> = Vec::new();
    for mut item in arr {
        if !item.is_object() {
            continue;
        }
        normalize_song_fields(&mut item, provider, true);
        if provider == "kugou_concept" {
            if let Some(m) = item.as_object_mut() {
                m.insert("provider".to_string(), Value::String("kugou_concept".to_string()));
            }
        }
        out.push(item);
        if out.len() >= limit {
            break;
        }
    }
    Ok(out)
}

async fn quick_read(canonical: &'static str) -> Value {
    let Some(ctx) = super::app_ctx() else {
        return json!({ "error": "AppContext 未初始化" });
    };
    let win = ctx.get_webview_window("main");
    match crate::cmd_bridge::invoke(&ctx, win.as_ref(), canonical, json!({})).await {
        Ok(v) => v,
        Err(e) => json!({ "error": e }),
    }
}

pub async fn exec_high_level(id: &str, args: Value) -> Result<Value, String> {
    match id {
        "ui_get_state" => ui_bridge::request(UiAction::GetState, ui_timeout()).await,
        "ui_navigate" => {
            let path = req_str(&args, "path")?;
            if !path.starts_with('/') || path.contains("..") {
                return Err("path 必须是以 / 开头的内部路由路径，且不能包含 ..".to_string());
            }
            let show_window = args.get("show_window").and_then(Value::as_bool).unwrap_or(false);
            ui_bridge::request(UiAction::Navigate { path, show_window }, ui_timeout()).await
        }
        "ui_back" => ui_bridge::request(UiAction::Back, ui_timeout()).await,
        "ui_open_settings_section" => {
            let section = req_str(&args, "section")?;
            if !SECTION_IDS.contains(&section.as_str()) {
                return Err(format!(
                    "未知的设置分区「{section}」，可选：general/appearance/advanced/hotkeys/network/mcp/sponsor/about"
                ));
            }
            ui_bridge::request(UiAction::OpenSettingsSection { section }, ui_timeout()).await
        }
        "ui_set_theme" => {
            let mode = req_str(&args, "mode")?;
            if !matches!(mode.as_str(), "dark" | "light" | "system") {
                return Err(format!("mode「{mode}」无效，必须是 dark、light 或 system"));
            }
            ui_bridge::request(UiAction::SetTheme { mode }, ui_timeout()).await
        }
        "ui_set_accent" => {
            let raw_hex = req_str(&args, "hex")?;
            let clean = raw_hex.trim().trim_start_matches('#');
            if clean.len() != 6 || !clean.chars().all(|c| c.is_ascii_hexdigit()) {
                return Err(format!("hex 颜色「{raw_hex}」格式无效，应为 #RRGGBB（6 位十六进制）"));
            }
            let hex = u32::from_str_radix(clean, 16).map_err(|e| format!("解析 hex 颜色失败: {e}"))?;
            ui_bridge::request(UiAction::SetAccent { hex }, ui_timeout()).await
        }
        "ui_set_glass" => {
            let enabled = args.get("enabled").and_then(Value::as_bool);
            let blur = args
                .get("blur")
                .and_then(Value::as_f64)
                .map(|v| (v as f32).clamp(0.0, 40.0));
            ui_bridge::request(UiAction::SetGlass { enabled, blur }, ui_timeout()).await
        }
        "ui_toast" => {
            let message_raw = req_str(&args, "message")?;
            let message = super::util::truncate_chars(&message_raw, 300);
            let kind = args.get("kind").and_then(Value::as_str).unwrap_or("info").to_string();
            if !matches!(kind.as_str(), "info" | "success" | "warning" | "error") {
                return Err(format!("toast kind「{kind}」无效，必须是 info/success/warning/error 之一"));
            }
            ui_bridge::request(UiAction::Toast { kind, message }, ui_timeout()).await
        }
        "ui_list_windows" => ui_bridge::request(UiAction::ListWindows, ui_timeout()).await,
        "ui_show_main_window" => {
            let ctx = super::app_ctx().ok_or_else(|| "MCP 尚未初始化（AppContext 缺失）".to_string())?;
            if let Some(w) = ctx.get_webview_window("main") {
                let r = crate::cmd_bridge::invoke(&ctx, Some(&w), "tray::show_window", json!({})).await?;
                Ok(if r.is_null() {
                    json!({ "ok": true, "message": "主窗口已显示并聚焦" })
                } else {
                    r
                })
            } else {
                crate::main_window::rebuild_main_window(&ctx);
                let registered = ctx.get_webview_window("main").is_some();
                Ok(json!({
                    "ok": true,
                    "rebuilt": true,
                    "window_registered": registered,
                    "message": "已直调后端触发主窗口重建与显示（不经过 UI 队列）；窗口前端挂载就绪后可调用 ui_get_state 核实",
                }))
            }
        }
        "ui_hide_main_window" => {
            let ctx = super::app_ctx().ok_or_else(|| "MCP 尚未初始化（AppContext 缺失）".to_string())?;
            let w = ctx
                .get_webview_window("main")
                .ok_or_else(|| "主窗口句柄当前不存在，无需隐藏（或窗口已销毁）".to_string())?;
            let r = crate::cmd_bridge::invoke(&ctx, Some(&w), "tray::minimize_to_tray", json!({})).await?;
            Ok(if r.is_null() {
                json!({ "ok": true, "message": "主窗口已隐藏到系统托盘" })
            } else {
                r
            })
        }
        "ui_window_action" => {
            let label = req_str(&args, "label")?;
            const WINDOW_LABELS: [&str; 7] = [
                "main", "desktop-lyrics", "dynamic-island", "vertical-overlay", "overlay-native", "mood", "sensor-monitor",
            ];
            if !WINDOW_LABELS.contains(&label.as_str()) {
                return Err(format!(
                    "窗口 label「{label}」不在白名单内，可选：{}",
                    WINDOW_LABELS.join("、")
                ));
            }
            let action = req_str(&args, "action")?;
            let op = match action.as_str() {
                "show" => WindowOp::Show,
                "hide" => WindowOp::Hide,
                "focus" => WindowOp::Focus,
                "minimize" => WindowOp::Minimize,
                "maximize" => WindowOp::Maximize,
                "unmaximize" => WindowOp::Unmaximize,
                _ => return Err(format!("action「{action}」不支持，可选 show/hide/focus/minimize/maximize/unmaximize")),
            };
            ui_bridge::request(UiAction::WindowAction { label, op }, ui_timeout()).await
        }
        "ui_close_window" => {
            let label = req_str(&args, "label")?;
            if label != "mood" && label != "sensor-monitor" {
                return Err("ui_close_window 仅允许关闭 mood 或 sensor-monitor；主窗口请用 ui_hide_main_window，桌面歌词请用 music_desktop_lyrics，悬浮框请用对应 overlay 开关命令".to_string());
            }
            ui_bridge::request(
                UiAction::WindowAction { label, op: WindowOp::Close },
                ui_timeout(),
            )
            .await
        }
        "ui_open_url" => {
            let url = req_str(&args, "url")?;
            let lower = url.to_ascii_lowercase();
            if !lower.starts_with("http://") && !lower.starts_with("https://") {
                return Err("url 必须以 http:// 或 https:// 开头（拒绝 file: 等非网页协议）".to_string());
            }
            let ctx = super::app_ctx().ok_or_else(|| "MCP 尚未初始化（AppContext 缺失）".to_string())?;
            let win = ctx.get_webview_window("main");
            crate::cmd_bridge::invoke(
                &ctx,
                win.as_ref(),
                "downloader::open_system_browser",
                json!({ "url": url }),
            )
            .await
        }
        "music_get_queue" => {
            let offset = int_arg(&args, "offset").unwrap_or(0).max(0) as usize;
            let limit = int_arg(&args, "limit").unwrap_or(100).clamp(1, 500) as usize;
            ui_bridge::request(UiAction::Music(MusicOp::GetQueue { offset, limit }), ui_timeout()).await
        }
        "music_get_now_playing" => {
            let mut v = crate::remote_access::music::state_json()?;
            if let Some(obj) = v.as_object_mut() {
                obj.remove("coverUrl");
                obj.remove("cover_url");
            }
            Ok(v)
        }
        "music_search_songs" => {
            let keywords = req_str(&args, "keywords")?;
            let provider = norm_provider(args.get("provider").and_then(Value::as_str))?;
            let limit = int_arg(&args, "limit").unwrap_or(20).clamp(1, 50) as usize;
            let ctx = super::app_ctx().ok_or_else(|| "MCP 尚未初始化（AppContext 缺失）".to_string())?;
            let items = search_songs_inner(ctx, &keywords, &provider, limit).await?;
            Ok(json!({ "provider": provider, "count": items.len(), "items": items }))
        }
        "music_play_song" => {
            let provider_param = args
                .get("provider")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty());
            let (songs_json, index): (Vec<Value>, usize) = if let Some(song_obj) = args.get("song").filter(|v| v.is_object()) {
                let mut s = song_obj.clone();
                normalize_song_fields(&mut s, provider_param.unwrap_or("netease"), true);
                (vec![s], 0)
            } else if let Some(kw) = args
                .get("keywords")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let idx = int_arg(&args, "index").unwrap_or(0);
                if idx < 0 {
                    return Err(format!("index 必须 >= 0（当前为 {idx}）"));
                }
                let index = idx as usize;
                if index >= 50 {
                    return Err(format!("index={index} 超出可选范围（最多搜索前 50 条，index 最大 49）"));
                }
                let provider = norm_provider(provider_param)?;
                let ctx = super::app_ctx().ok_or_else(|| "MCP 尚未初始化（AppContext 缺失）".to_string())?;
                let found = search_songs_inner(ctx, kw, &provider, 50).await?;
                if index >= found.len() {
                    return Err(format!(
                        "第 {} 条不存在（index={index} 越界），仅搜到 {} 条",
                        index + 1,
                        found.len()
                    ));
                }
                (found, index)
            } else if let Some(id) = args
                .get("id")
                .and_then(Value::as_str)
                .map(str::trim)
                .filter(|s| !s.is_empty())
            {
                let provider = norm_provider(provider_param)?;
                let name = args.get("name").and_then(Value::as_str).unwrap_or("");
                let artist = args.get("artist").and_then(Value::as_str).unwrap_or("");
                let song = json!({
                    "id": id,
                    "name": name,
                    "artist": artist,
                    "provider": provider,
                    "album": "",
                    "cover": "",
                    "duration": 0,
                    "playable": true,
                });
                (vec![song], 0)
            } else {
                return Err("music_play_song 参数不足：需三选一提供 song（歌曲对象）、keywords（搜索关键词）或 id（歌曲 ID）".to_string());
            };
            ui_bridge::request(
                UiAction::Music(MusicOp::PlaySongs { songs_json, index }),
                ui_timeout(),
            )
            .await
        }
        "music_play_queue_index" => {
            let index = non_neg_usize_arg(&args, "index")?;
            ui_bridge::request(UiAction::Music(MusicOp::PlayIndex { index }), ui_timeout()).await
        }
        "music_queue_add" => {
            let arr = args
                .get("songs")
                .and_then(Value::as_array)
                .ok_or_else(|| "songs 必须是歌曲对象数组".to_string())?;
            if arr.is_empty() {
                return Err("songs 数组不能为空".to_string());
            }
            let mut songs_json: Vec<Value> = Vec::with_capacity(arr.len());
            for item in arr {
                if !item.is_object() {
                    return Err("songs 数组中的每一项都必须是 JSON 对象".to_string());
                }
                let mut s = item.clone();
                normalize_song_fields(&mut s, "", false);
                songs_json.push(s);
            }
            ui_bridge::request(UiAction::Music(MusicOp::AppendToQueue { songs_json }), ui_timeout()).await
        }
        "music_queue_remove" => {
            let index = non_neg_usize_arg(&args, "index")?;
            ui_bridge::request(UiAction::Music(MusicOp::RemoveFromQueue { index }), ui_timeout()).await
        }
        "music_queue_reorder" => {
            let from = non_neg_usize_arg(&args, "from")?;
            let to = non_neg_usize_arg(&args, "to")?;
            ui_bridge::request(UiAction::Music(MusicOp::ReorderQueue { from, to }), ui_timeout()).await
        }
        "music_queue_clear" => ui_bridge::request(UiAction::Music(MusicOp::ClearQueue), ui_timeout()).await,
        "music_playback_control" => {
            let action = req_str(&args, "action")?;
            if !matches!(action.as_str(), "toggle" | "play" | "pause" | "next" | "prev" | "seek") {
                return Err(format!("action「{action}」无效，必须是 toggle/play/pause/next/prev/seek 之一"));
            }
            let position_ms = match int_arg(&args, "position_ms") {
                Some(ms) if ms < 0 => return Err(format!("position_ms 必须 >= 0（当前为 {ms}）")),
                Some(ms) => ms,
                None if action == "seek" => {
                    return Err("action=seek 时必须提供 position_ms（>=0 的整数毫秒）".to_string())
                }
                None => 0,
            };
            let source = args.get("source").and_then(Value::as_str).unwrap_or("auto");
            if !matches!(source, "auto" | "app" | "external") {
                return Err(format!("source「{source}」无效，必须是 auto/app/external 之一"));
            }
            let is_external = match source {
                "external" => true,
                "app" => false,
                _ => crate::remote_access::music::snapshot().source.as_deref() == Some("external"),
            };
            if !is_external {
                return ui_bridge::request(
                    UiAction::Music(MusicOp::Playback { action, position_ms }),
                    ui_timeout(),
                )
                .await;
            }

            let ctx = super::app_ctx().ok_or_else(|| "MCP 尚未初始化（AppContext 缺失）".to_string())?;
            let Some(ext_state) = crate::external_player::current_state() else {
                return Err("未检测到外部播放器媒体会话（系统媒体控制当前无外部音乐会话）。请先在外部音乐客户端开始播放，或指定 source=「app」控制软件内播放器".to_string());
            };
            let is_playing = ext_state.is_playing;
            if action == "play" && is_playing {
                return Ok(json!({ "ok": true, "skipped": true, "target": "external", "playing": true, "message": "外部播放器已在播放中，幂等跳过" }));
            }
            if action == "pause" && !is_playing {
                return Ok(json!({ "ok": true, "skipped": true, "target": "external", "playing": false, "message": "外部播放器已处于暂停状态，幂等跳过" }));
            }
            let mapped = match action.as_str() {
                "toggle" | "play" | "pause" => "play-pause",
                "next" => "next",
                "prev" => "prev",
                "seek" => "seek",
                _ => "play-pause",
            };
            let mut out = crate::remote_access::music::control(&ctx, mapped, position_ms, Some("external"))?;
            if let Some(m) = out.as_object_mut() {
                m.insert("action".to_string(), Value::String(action));
                m.insert("position_ms".to_string(), json!(position_ms));
            }
            Ok(out)
        }
        "music_set_volume" => {
            let volume = args
                .get("volume")
                .and_then(Value::as_f64)
                .ok_or_else(|| "volume 必须是 0..=1 的数字".to_string())?
                .clamp(0.0, 1.0);
            ui_bridge::request(UiAction::Music(MusicOp::SetVolume { volume }), ui_timeout()).await
        }
        "music_set_play_mode" => {
            let mode = args.get("mode").and_then(Value::as_str).map(str::trim).filter(|s| !s.is_empty());
            if let Some(m) = mode {
                if !matches!(m, "list" | "heartbeat" | "shuffle" | "one") {
                    return Err(format!("mode「{m}」无效，必须是 list/heartbeat/shuffle/one 之一（或省略循环切换）"));
                }
            }
            ui_bridge::request(
                UiAction::Music(MusicOp::SetPlayMode { mode: mode.map(str::to_string) }),
                ui_timeout(),
            )
            .await
        }
        "music_like_song" => {
            let song_id = req_str(&args, "song_id")?;
            let like = args.get("like").and_then(Value::as_bool);
            ui_bridge::request(UiAction::Music(MusicOp::LikeSong { song_id, like }), ui_timeout()).await
        }
        "music_desktop_lyrics" => {
            let visible = args.get("visible").and_then(Value::as_bool);
            let locked = args.get("locked").and_then(Value::as_bool);
            let toggle = args.get("action").and_then(Value::as_str) == Some("toggle");
            ui_bridge::request(
                UiAction::Music(MusicOp::DesktopLyrics { visible, locked, toggle }),
                ui_timeout(),
            )
            .await
        }
        "music_set_source" => {
            let raw_provider = req_str(&args, "provider")?;
            let provider = norm_provider(Some(&raw_provider))?;
            ui_bridge::request(UiAction::Music(MusicOp::SetSource { provider }), ui_timeout()).await
        }
        "system_get_volume" => {
            let v = crate::host::async_rt::spawn_blocking(|| crate::remote_access::system_volume::get_pc_volume())
                .await
                .map_err(|e| format!("读取系统音量任务异常: {e}"))??;
            Ok(json!({ "percent": v.round() as i64 }))
        }
        "system_set_volume" => {
            let percent = args
                .get("percent")
                .and_then(Value::as_f64)
                .ok_or_else(|| "percent 必须是 0..100 的数字".to_string())?
                .clamp(0.0, 100.0);
            crate::host::async_rt::spawn_blocking(move || crate::remote_access::system_volume::set_pc_volume(percent as f32))
                .await
                .map_err(|e| format!("设置系统音量任务异常: {e}"))??;
            Ok(json!({ "ok": true, "percent": percent }))
        }
        "epic_free_list" => ui_bridge::request(UiAction::EpicFreeFetch, 25_000).await,
        "system_quick_status" => {
            let (memory, power_plan, website_acceleration, game_tunnel) = tokio::join!(
                quick_read("optimization::get_memory_status"),
                quick_read("optimization::get_active_power_plan"),
                quick_read("website_acceleration::website_acceleration_get_status"),
                quick_read("game_tunnel::game_tunnel_get_state"),
            );
            let overlay_active = match crate::overlay_panel::get_overlay_panel_status().await {
                Ok(b) => json!(b),
                Err(e) => json!({ "error": e }),
            };
            let crosshair_active = json!(crate::crosshair::is_active());
            let snap = super::status_snapshot();
            let mcp_status = json!({
                "running": snap.running,
                "url": snap.url,
                "session_count": snap.session_count,
                "sse_count": snap.sse_count,
                "exposed_tool_count": snap.exposed_tool_count,
                "in_flight_count": snap.in_flight_count,
            });
            Ok(json!({
                "memory": memory,
                "power_plan": power_plan,
                "overlay_active": overlay_active,
                "crosshair_active": crosshair_active,
                "website_acceleration": website_acceleration,
                "game_tunnel": game_tunnel,
                "mcp_status": mcp_status,
            }))
        }
        other => Err(format!("未知的高层工具 id「{other}」")),
    }
}
