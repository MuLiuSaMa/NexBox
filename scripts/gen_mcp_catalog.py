#!/usr/bin/env python3
"""NexBox MCP 后端命令目录静态生成器（纯 Python 标准库，不调用 cargo/rustc/应用/网络）。

用法（统一带 -I -B -X utf8，不留 __pycache__）：
    python -I -B -X utf8 scripts/gen_mcp_catalog.py          # 生成并全内存自检，原子替换 catalog_generated.rs
    python -I -B -X utf8 scripts/gen_mcp_catalog.py --check  # 只读校验磁盘生成文件与交叉契约

绝不接入 build.rs；所有解析均在词法掩码 clean_text 上定位、按相同字符偏移回原文读取字符串/文档。
"""
from __future__ import annotations

import argparse
import bisect
from collections import Counter, defaultdict
import json
import os
from pathlib import Path
import re
import sys

ROOT = Path(__file__).resolve().parents[1]
SRC = ROOT / "desktop" / "src"
MCP_DIR = SRC / "mcp_server"
OUT_PATH = MCP_DIR / "catalog_generated.rs"
CATALOG_RS_PATH = MCP_DIR / "catalog.rs"
CURATED_RS_PATH = MCP_DIR / "curated.rs"
CMD_BRIDGE_PATH = SRC / "cmd_bridge.rs"

TIERS = ("ReadOnly", "LightControl", "SystemWrite", "Destructive")
NAME_RE = re.compile(r"^[a-zA-Z0-9_-]{1,64}$")

# ---------------------------------------------------------------------------
# §4.1 16 个互斥分组与预期精确命令数
# ---------------------------------------------------------------------------

EXPECTED_GROUP_COUNTS = {
    "music": 134,
    "audio": 21,
    "hardware": 19,
    "system": 36,
    "ui": 60,
    "overlay": 62,
    "game": 77,
    "network": 28,
    "tunnel": 19,
    "optimize": 102,
    "storage": 30,
    "downloads": 48,
    "apps-drivers": 37,
    "remote": 15,
    "content": 9,
    "lifecycle": 3,
}
GROUP_IDS = frozenset(EXPECTED_GROUP_COUNTS)

GROUP_LABEL_ZH_FALLBACK = {
    "music": "音乐与播放",
    "audio": "音频与音效",
    "hardware": "硬件与传感器",
    "system": "系统与服务",
    "ui": "界面与热键",
    "overlay": "悬浮框准心与滤镜",
    "game": "游戏工具与平台",
    "network": "网络优化与测速",
    "tunnel": "联机与网站加速",
    "optimize": "系统优化与调度",
    "storage": "存储清理与磁盘",
    "downloads": "下载与社区工具",
    "apps-drivers": "应用驱动与运行库",
    "remote": "远程接入与剪贴板",
    "content": "资讯与项目信息",
    "lifecycle": "生命周期与更新",
}

LIFECYCLE_CANONICALS = frozenset({
    "tray::exit_app",
    "advanced::restart_app",
    "downloader::install_update",
})

UI_OPEN_BROWSER_CANONICALS = frozenset({
    "downloader::open_system_browser",
    "delta_force::open_url_in_system_browser",
})

STORAGE_ADVANCED_CANONICALS = frozenset({
    "advanced::get_storage_sizes",
    "advanced::clear_cache",
    "advanced::clear_data",
})

MOD_GROUP = {
    "music_api": "music", "music_player": "music", "music": "music", "smtc": "music", "external_player": "music",
    "audio_eq": "audio", "media_keys": "audio",
    "hardware": "hardware", "sensor": "hardware", "sensor_monitor": "hardware", "hardware_report": "hardware",
    "performance": "hardware", "display_overview": "hardware",
    "process_detail": "system", "service_manager": "system", "power_settings": "system", "system_fonts": "system",
    "bsod_log": "system", "time_sync": "system", "startup_manager": "system", "context_menu": "system", "auto_start": "system",
    "main_window": "ui", "hotkey": "ui", "feature_flags": "ui", "video_bg": "ui", "tray": "ui",
    "overlay_panel": "overlay", "vertical_overlay": "overlay", "crosshair": "overlay", "crosshair_hold": "overlay",
    "island_window": "overlay", "display_filter": "overlay",
    "steam": "game", "delta_force": "game", "df_stats": "game", "game_launcher": "game", "game_mode": "game",
    "game_filter": "game", "game_win_key": "game", "mouse_poll": "game", "autoclicker": "game", "nvidia_recording": "game",
    "network_optimize": "network", "speedtest": "network", "game_ping": "network", "nic_aggregation": "network",
    "game_tunnel": "tunnel", "website_acceleration": "tunnel",
    "optimization": "optimize", "cpu_scheduler": "optimize", "game_process_optimize": "optimize",
    "anticheat": "optimize", "vtx_virtualization": "optimize", "security_config": "optimize",
    "storage_scan": "storage", "storage_clean": "storage", "disk_speed_test": "storage", "disk_optimize": "storage",
    "ai_tool_cleaner": "storage", "shader_cache": "storage", "pso_cache": "storage",
    "downloader": "downloads", "download_accelerator": "downloads", "community_tools": "downloads",
    "thirdparty_tools": "downloads", "uapi": "downloads",
    "app_manager": "apps-drivers", "pawnio_driver": "apps-drivers", "peripheral_drivers": "apps-drivers",
    "nvidia_driver_download": "apps-drivers", "runtime_repair": "apps-drivers", "dotnet_completion": "apps-drivers",
    "gpu_rename": "apps-drivers", "cpu_rename": "apps-drivers", "vac_repair": "apps-drivers", "nvapi": "apps-drivers",
    "remote_access": "remote",
    "ads": "content", "announcement": "content", "qq_group": "content", "contributor": "content",
    "sponsor": "content", "thanks": "content",
}


def group_for(canonical: str) -> str:
    if canonical in LIFECYCLE_CANONICALS:
        return "lifecycle"
    if canonical in UI_OPEN_BROWSER_CANONICALS:
        return "ui"
    if canonical in STORAGE_ADVANCED_CANONICALS:
        return "storage"
    if canonical.startswith("utils::sys_info::"):
        return "system"
    if canonical.startswith("utils::cursor::") or canonical.startswith("utils::lyrics_btn::"):
        return "ui"
    if "::" not in canonical:
        return "ui"
    return MOD_GROUP[canonical.split("::", 1)[0]]


# ---------------------------------------------------------------------------
# 安全分级：Destructive 精确规则 + EXACT_TIER + ReadOnly 白名单 + SystemWrite 兜底
# ---------------------------------------------------------------------------

EXACT_DESTRUCTIVE_EXTRA = frozenset({
    "advanced::clear_data",
    "downloader::delete_download_file",
    "steam::delete_steam_account",
    "storage_clean::clean_storage_items",
    "storage_clean::empty_recycle_bin_cmd",
    "storage_scan::delete_junk_files",
    "storage_scan::delete_large_file",
    "ai_tool_cleaner::delete_ai_tool_caches",
    "music::delete_cover_cache_files",
    "nvidia_recording::delete_nvidia_recording_video",
    "hardware_report::clear_hardware_data",
})


def is_destructive(canonical: str, bare: str) -> bool:
    return (
        canonical in LIFECYCLE_CANONICALS
        or "uninstall" in bare
        or canonical in EXACT_DESTRUCTIVE_EXTRA
    )


# music_api 中写云端账号/登录态或落盘依赖的命令（其余 music_api 查询/二维码生成均为只读）
MUSIC_API_SYSTEM_WRITE = frozenset({
    "music_api::music_login_cookie",
    "music_api::kugou_login_cookie",
    "music_api::qq_login_cookie",
    "music_api::qishui::qishui_login_cookie",
    "music_api::music_logout",
    "music_api::kugou_logout",
    "music_api::migu_logout",
    "music_api::qq_logout",
    "music_api::qishui::qishui_logout",
    "music_api::kugou_concept::kugou_concept_logout",
    "music_api::music_login_qr_check",
    "music_api::qishui::qishui_qr_check",
    "music_api::kugou_concept::kugou_concept_qr_check",
    "music_api::kugou_concept::kugou_concept_password_login",
    "music_api::kugou_concept::kugou_concept_phone_login",
    "music_api::kugou_concept::kugou_concept_send_captcha",
    "music_api::kugou_concept::kugou_concept_sign",
    "music_api::kugou_concept::kugou_concept_claim_vip",
    "music_api::kugou_concept::kugou_concept_submit_verify",
    "music_api::music_like",
    "music_api::kugou_like_toggle",
    "music_api::qq_like_toggle",
    "music_api::qishui::qishui_like_toggle",
    "music_api::music_playlist_subscribe",
    "music_api::music_send_comment",
    "music_api::music_switch_provider",
    "music_api::qishui::qishui_deps_download",
    # 注：qishui_deps_download 下载并安装签名依赖文件到本地目录
})
assert len(MUSIC_API_SYSTEM_WRITE) == 27  # 27 个 music_api 写入项（另 2 个轻控打开类见下）

LIGHT_CONTROL_CANONICALS = frozenset({
    # 本地音乐播放/音量/进度/频谱与 SMTC 同步
    "music_player::commands::music_play_file",
    "music_player::commands::music_play_url",
    "music_player::commands::music_pause",
    "music_player::commands::music_resume",
    "music_player::commands::music_toggle",
    "music_player::commands::music_seek",
    "music_player::commands::music_set_volume",
    "music_player::commands::music_stop",
    "music_player::commands::music_spectrum_subscribe",
    "smtc::smtc_update_state",
    "smtc::smtc_clear",
    "external_player::external_control",
    # EQ 实时音效参数与媒体键开关（start/stop_eq_engine 会切换默认音频设备并写临时文件，归 SystemWrite）
    "audio_eq::apply_eq_preset",
    "audio_eq::update_eq_bands",
    "audio_eq::update_eq_effects",
    "audio_eq::update_eq_preamp",
    "media_keys::set_media_keys_enabled",
    # 悬浮框/垂直悬浮框/准心/按住连点/灵动岛显隐与外观
    "overlay_panel::start_overlay_panel",
    "overlay_panel::stop_overlay_panel",
    "overlay_panel::toggle_overlay_panel",
    "overlay_panel::update_overlay_settings",
    "overlay_panel::reset_overlay_position",
    "overlay_panel::set_overlay_drag_mode",
    "overlay_panel::set_active_gpu_index",
    "vertical_overlay::start_vertical_overlay",
    "vertical_overlay::stop_vertical_overlay",
    "vertical_overlay::reset_vertical_overlay_position",
    "vertical_overlay::resize_vertical_overlay",
    "vertical_overlay::save_vertical_overlay_position",
    "vertical_overlay::set_vertical_overlay_click_through",
    "vertical_overlay::vertical_overlay_ready",
    "crosshair::toggle_crosshair",
    "crosshair::update_crosshair_settings",
    "crosshair_hold::set_crosshair_hold_enabled",
    "island_window::set_dynamic_island_enabled",
    "island_window::dynamic_island_set_click_through",
    # 屏幕滤镜开关与实时预设应用（save_*/set_filter_settings/import_icc_profile/download_icc_tools 归 SystemWrite）
    "display_filter::enable_filter",
    "display_filter::disable_filter",
    "display_filter::toggle_filter",
    "display_filter::apply_preset",
    "display_filter::apply_filter_stack",
    "display_filter::apply_icc_preset",
    "display_filter::apply_user_filter_preset",
    "display_filter::restore_filter_state",
    "display_filter::set_active_display",
    # 打开系统浏览器/定位文件/内部窗口与登录窗口
    "downloader::open_system_browser",
    "delta_force::open_url_in_system_browser",
    "music_api::music_open_login_window",
    "music_api::audio_proxy::cmd_get_proxy_port",
    "community_tools::open_community_zip",
    "community_tools::gitcode_login_start",
    "df_stats::open_df_stats_login",
    "df_stats::close_df_stats_login",
    "delta_force::open_platform_window",
    "open_mood_window",
    "sensor_monitor::open_sensor_monitor",
    "bsod_log::bsod_open_dump_dir",
    "bsod_log::bsod_reveal_dump",
    "storage_scan::reveal_large_file",
    "nvidia_recording::reveal_video_in_explorer",
    "nvidia_recording::open_video_with_system_player",
    "remote_access::transfer::cmd_transfer_reveal",
    "download_accelerator::accel_reveal_file",
    "tray::minimize_to_tray",
    "tray::show_window",
    "tray::check_update_and_show",
    "main_window::main_window_ready",
    # 系统文件/目录选择对话框（只返回用户所选路径或预览，不写盘安装）
    "pso_cache::pso_choose",
    "community_tools::pick_community_download_dir",
    "community_tools::pick_community_icon",
    "community_tools::pick_community_package",
    "crosshair::pick_crosshair_image",
    "video_bg::pick_image_background",
    "video_bg::pick_video_file",
    "game_process_optimize::select_game_executable",
    "game_launcher::select_exe_file",
    "display_filter::select_icc_file",
    # 已安装客户端/游戏启动与商店/目录页面
    "steam::launch_steam_client",
    "steam::launch_steam_game",
    "steam::open_steam_store_page",
    "steam::open_game_folder",
    "game_launcher::launch_game",
    # 测速/进程监控/扫描取消/内存缓存失效
    "speedtest::start_speedtest",
    "speedtest::stop_speedtest",
    "process_detail::start_process_monitor",
    "process_detail::stop_process_monitor",
    "storage_scan::cancel_large_file_scan",
    "community_tools::invalidate_community_cache",
    # 鼠标轮询与连点器启停
    "mouse_poll::mouse_poll_start",
    "mouse_poll::mouse_poll_stop",
    "autoclicker::autoclicker_start",
    "autoclicker::autoclicker_stop",
    "autoclicker::autoclicker_toggle",
    "autoclicker::autoclicker_update",
    # 本地轻量开关（tray 关窗行为、热键开关启用位、宿主内存与歌词窗点击穿透/居中）
    "tray::set_close_behavior",
    "tray::set_dont_ask_again",
    "main_window::set_memory_saving_mode",
    "set_lyrics_webview_memory_level",
    "hotkey::set_autoclicker_hotkey_enabled",
    "hotkey::set_crosshair_hotkey_enabled",
    "hotkey::set_filter_hotkey_enabled",
    "hotkey::set_hotkeys_enabled_cmd",
    "hotkey::set_music_next_hotkey_enabled",
    "hotkey::set_music_playpause_hotkey_enabled",
    "hotkey::set_music_prev_hotkey_enabled",
    "hotkey::set_overlay_hotkey_enabled",
    "utils::cursor::center_lyrics_window",
    "utils::cursor::clamp_lyrics_window_position",
    "utils::cursor::set_desktop_lyrics_click_through",
    "utils::lyrics_btn::disable_lyrics_unlock_hook",
    "utils::lyrics_btn::enable_lyrics_unlock_hook",
    "utils::lyrics_btn::set_lyrics_unlock_hook_armed",
})

# EXACT_TIER 显式覆盖表：优先于所有前缀规则（保证 check_df_stats_login 等写状态陷阱不被前缀误标只读）
EXACT_TIER = {}
for _c in LIGHT_CONTROL_CANONICALS:
    EXACT_TIER[_c] = "LightControl"
for _c in MUSIC_API_SYSTEM_WRITE:
    EXACT_TIER[_c] = "SystemWrite"
EXACT_TIER.update({
    "df_stats::check_df_stats_login": "SystemWrite",  # 会恢复/续期并写回持久化 cookie，失效时清除登录态
    "df_stats::df_stats_qr_poll": "SystemWrite",
    "df_stats::df_stats_qr_wx_poll": "SystemWrite",
    "df_stats::df_stats_finish_login": "SystemWrite",
    "network_optimize::clear_dns_cache": "SystemWrite",
    "optimization::flush_dns": "SystemWrite",
    "steam::switch_steam_account": "SystemWrite",
})

# 非 get_/list_ 等标准前缀但已逐个人工核实的纯只读查询 canonical（bare 全唯一，用 canonical 最直观无歧义）
READONLY_EXTRA = frozenset({
    "music_player::commands::music_state",
    "external_player::external_player_state",
    "steam::steam_debug",
    "steam::format_file_size",
    "nvapi::diagnose_nvapi",
    "disk_speed_test::disk_speed_test_running",
    "island_window::island_cursor_probe",
    "autoclicker::autoclicker_get_status",
    "anticheat::anticheat_get_auto_detect_status",
    "anticheat::anticheat_get_groups",
    "game_mode::game_mode_get_config",
    "game_mode::game_mode_get_status",
    "game_tunnel::game_tunnel_get_config",
    "game_tunnel::game_tunnel_get_state",
    "game_tunnel::game_tunnel_probe_port",
    "game_tunnel::game_tunnel_diagnostics",
    "feature_flags::feature_flags_query",
    "feature_flags::feature_flags_status",
    "website_acceleration::website_acceleration_get_catalog",
    "website_acceleration::website_acceleration_get_status",
    "website_acceleration::website_acceleration_is_admin",
    "website_acceleration::website_acceleration_probe",
    "nic_aggregation::nic_aggregation_get_state",
    "nic_aggregation::nic_aggregation_check_adapters",
    "network_optimize::test_dns_latency",
    "time_sync::ntp_query",
    "bsod_log::bsod_collect_evidence",
    "dotnet_completion::dotnet_completion_scan",
    "download_accelerator::accel_get_save_dir",
    "download_accelerator::accel_list",
    "download_accelerator::accel_scan_unfinished",
    "nvidia_driver_download::detect_current_nvidia_gpu",
    "nvidia_driver_download::fetch_nvidia_drivers",
    "nvidia_recording::scan_nvidia_recordings",
    "pso_cache::pso_detect",
    "pso_cache::pso_scan",
    "startup_manager::find_startup_key_in_registry",
    "startup_manager::locate_startup_file",
    # 显式白名单内的纯扫描命令（不改系统；scan_ 前缀不在自动白名单内，未来新增 scan_ 默认落 SystemWrite）
    "ai_tool_cleaner::scan_ai_tool_caches",
    "context_menu::scan_context_menu_items",
    "context_menu::scan_drives",
    "context_menu::scan_this_pc_items",
    "optimization::scan_registry_tweaks",
    "service_manager::scan_services",
    "shader_cache::scan_shader_caches",
    "startup_manager::scan_startup_items",
    "storage_clean::scan_storage_items",
    "storage_scan::scan_junk_categories",
    "storage_scan::scan_junk_category",
    "storage_scan::scan_large_files",
    # remote_access 只读查询（cmd_get_remote_access 结果在工具层剔除 pairing_code）
    "remote_access::cmd_get_remote_access",
    "remote_access::cmd_list_pair_requests",
    "remote_access::cmd_list_paired_devices",
    "remote_access::clipboard_sync::cmd_get_clipboard_sync",
    "remote_access::transfer::cmd_transfer_list",
    "remote_access::transfer::cmd_transfer_unsaved_count",
})

RO_PREFIXES = ("get_", "list_", "is_", "check_", "query_", "has_", "read_", "exists")


def classify_tier(canonical: str) -> str:
    bare = canonical.rsplit("::", 1)[-1]
    if is_destructive(canonical, bare):
        return "Destructive"
    if canonical in EXACT_TIER:
        return EXACT_TIER[canonical]
    if canonical.startswith("music_api::"):
        # music_api 中未被 EXACT_TIER 覆盖的均为只读曲库/搜索/歌词/登录态查询与二维码取码
        return "ReadOnly"
    if bare.startswith(RO_PREFIXES):
        return "ReadOnly"
    if canonical in READONLY_EXTRA:
        return "ReadOnly"
    # 保守兜底：未明确归入只读/轻控/危险的写入一律 SystemWrite，绝不误标 ReadOnly
    return "SystemWrite"


EXPECTED_NEEDS_WINDOW = frozenset({
    "downloader::download_file",
    "downloader::download_update",
    "display_filter::download_icc_tools",
    "thirdparty_tools::download_tool",
    "runtime_repair::repair_runtime",
    "dotnet_completion::dotnet_completion_install",
    "dotnet_completion::dotnet_completion_download_only",
    "storage_scan::update_winapp2_rules",
    "storage_scan::scan_large_files",
    "tray::minimize_to_tray",
    "tray::show_window",
})

NON_CANONICAL_ARM_BARES = frozenset({
    "website_acceleration_check_environment",
    "website_acceleration_clean_foreign_hosts",
})

PROGRESS_EVENTS_MAP = {
    "downloader::download_file": ["download-progress"],
    "downloader::download_update": ["download-progress"],
    "display_filter::download_icc_tools": ["icc-tools-download-progress"],
    "thirdparty_tools::download_tool": ["tool-download-progress"],
    "runtime_repair::repair_runtime": ["runtime-repair-progress"],
    "dotnet_completion::dotnet_completion_install": ["dotnet-completion-progress"],
    "dotnet_completion::dotnet_completion_download_only": ["dotnet-completion-progress"],
    "storage_scan::update_winapp2_rules": ["winapp2-update:progress"],
    "storage_scan::scan_large_files": ["large-file-scan:progress", "large-file-scan:cancelled"],
    "tray::minimize_to_tray": [],
    "tray::show_window": [],
    "download_accelerator::accel_start": ["accel-progress"],
    "speedtest::start_speedtest": ["speedtest-progress"],
    "disk_speed_test::disk_speed_test_start": ["disk-speedtest:progress"],
    "vac_repair::run_vac_repair": ["vac-repair-output", "vac-repair-done"],
    "community_tools::install_community_tool": ["community-install-progress"],
}

EXPECTED_HIGH_LEVEL_NAMES = frozenset({
    "ui_get_state", "ui_navigate", "ui_back", "ui_open_settings_section", "ui_set_theme", "ui_set_accent",
    "ui_set_glass", "ui_toast", "ui_list_windows", "ui_show_main_window", "ui_hide_main_window",
    "ui_window_action", "ui_close_window", "ui_open_url",
    "music_get_queue", "music_get_now_playing", "music_search_songs", "music_play_song",
    "music_play_queue_index", "music_queue_add", "music_queue_remove", "music_queue_reorder",
    "music_queue_clear", "music_playback_control", "music_set_volume", "music_set_play_mode",
    "music_like_song", "music_desktop_lyrics", "music_set_source",
    "system_get_volume", "system_set_volume", "epic_free_list", "system_quick_status",
})
assert len(EXPECTED_HIGH_LEVEL_NAMES) == 33

META_TOOL_NAMES = frozenset({"nexbox_list_commands", "nexbox_call_command"})


# ---------------------------------------------------------------------------
# 中文描述：显式覆盖表 > 领域模板 > /// 首段 > 通用兜底
# ---------------------------------------------------------------------------

CURATED_DESC_ZH = {
    # ---- Destructive 全部 19 项（明确影响说明，配合 confirm 门） ----
    "tray::exit_app": "退出 NexBox 应用并终止进程（不可撤销，会中断所有后台任务）",
    "advanced::restart_app": "重启 NexBox 应用：关闭当前进程并重新启动（会中断当前会话与后台任务）",
    "downloader::install_update": "运行已下载的更新安装包并退出当前应用以完成升级",
    "app_manager::uninstall_app": "卸载指定的已安装应用（执行其卸载程序，删除应用文件与相关配置）",
    "audio_eq::uninstall_virtual_audio_driver": "卸载虚拟声卡驱动（会影响依赖该虚拟设备的音频路由与 EQ）",
    "game_tunnel::game_tunnel_uninstall_component": "卸载 EasyTier 联机组件文件（移除后需重新下载安装才能建房/加入联机）",
    "pawnio_driver::uninstall_pawnio_driver": "卸载 PawnIO 内核驱动（依赖该驱动的硬件传感器读取与监控会失效）",
    "steam::uninstall_steam_game": "通过 Steam 卸载指定游戏本体文件（删除本地游戏安装内容，释放磁盘空间）",
    "advanced::clear_data": "清除全部用户数据并重置应用：删除漫游与本地配置目录（含登录 cookie、设置与缓存），高危不可逆",
    "downloader::delete_download_file": "从磁盘删除指定的已下载文件（不可恢复）",
    "steam::delete_steam_account": "删除本地记录的指定 Steam 账号登录信息（不可恢复，需重新登录）",
    "storage_clean::clean_storage_items": "按选定存储清理项永久删除对应缓存/垃圾文件并释放空间（删除后不可恢复）",
    "storage_clean::empty_recycle_bin_cmd": "清空 Windows 回收站，永久删除回收站内全部文件（不可恢复）",
    "storage_scan::delete_junk_files": "永久删除指定路径的垃圾文件/目录（不含注册表；部分系统目录会先暂停占用服务再删除）",
    "storage_scan::delete_large_file": "从磁盘永久删除指定的大文件（删除后无法直接撤销）",
    "ai_tool_cleaner::delete_ai_tool_caches": "删除所选 AI 工具的本地缓存文件（不可恢复；下次启动相关工具时会重新生成部分缓存）",
    "music::delete_cover_cache_files": "删除本地歌曲封面缓存文件（删除后播放列表封面需重新加载或生成）",
    "nvidia_recording::delete_nvidia_recording_video": "永久删除指定的 NVIDIA 录屏视频文件（不可恢复）",
    "hardware_report::clear_hardware_data": "清除本地保存的硬件报告数据记录（不可恢复）",

    # ---- 硬件与传感器 ----
    "hardware::get_hardware": "获取整机硬件配置概览（CPU、主板、内存、显卡、硬盘、显示器等静态信息）",
    "hardware::get_cpu_load": "获取当前 CPU 负载使用率（百分比）",
    "hardware::get_gpu_status": "获取显卡实时状态（占用率、温度、显存、功耗等可用指标）",
    "hardware::get_disk_status": "获取磁盘容量、分区与实时读写状态",
    "hardware::is_nvidia_gpu": "检测当前机器是否配备 NVIDIA 显卡",
    "hardware::get_os_version": "获取 Windows 操作系统版本号与内部版本信息",
    "hardware::get_disk_health_info": "获取物理硬盘健康状态（SMART/健康度、温度、通电时间等可用信息）",
    "sensor_monitor::get_all_sensors": "读取全部可用的硬件传感器实时数据（温度、风扇转速、电压、功耗等）",
    "sensor::get_lhm_cpu_status": "获取 LibreHardwareMonitor 报告的 CPU 温度、负载与功耗状态",
    "sensor::get_lhm_gpu_status": "获取 LibreHardwareMonitor 报告的 GPU 温度、负载与显存状态",
    "sensor::restart_monitor_process": "重启传感器监控后台进程以重新初始化硬件读取（轻量运维恢复）",
    "sensor_monitor::open_sensor_monitor": "打开独立硬件传感器监控小窗口",
    "performance::get_performance_snapshot": "获取性能快照（CPU/GPU/内存/磁盘等实时指标汇总，只读）",
    "display_overview::get_display_overview": "获取显示器概览（分辨率、刷新率、色彩与连接信息）",
    "hardware_report::export_hardware_report": "将当前硬件信息导出为本地报告文件（写文件到指定位置）",
    "hardware_report::save_hardware_share_image": "生成并保存硬件分享图到本地路径（写入图片文件）",
    "hardware_report::get_hardware_recording_status": "查询硬件报告/录制相关状态",

    # ---- 系统优化与网络 ----
    "optimization::get_memory_status": "查询当前内存总量、已用/可用内存与工作集概况",
    "optimization::optimize_memory": "执行内存优化（清理工作集/整理可用内存），可能短暂增加 CPU 占用",
    "optimization::scan_registry_tweaks": "扫描注册表优化项当前应用状态（只读扫描，不修改注册表）",
    "optimization::apply_registry_tweak": "按名称应用单项注册表系统优化（写入注册表，建议先备份/记录原状态）",
    "optimization::batch_apply_registry_tweaks": "按名称列表批量应用注册表优化项（写入注册表，逐项返回成败结果）",
    "optimization::restore_registry_tweak": "恢复指定注册表优化项到默认/原始状态（写回注册表）",
    "optimization::clean_temp_files": "清理 Windows 临时目录文件（删除临时文件释放空间）",
    "optimization::get_active_power_plan": "查询当前生效的 Windows 电源计划（GUID 与名称）",
    "optimization::get_builtin_power_plans": "获取 Windows 内置电源计划列表",
    "optimization::get_system_power_plans": "获取系统全部电源计划（含导入/自定义计划）",
    "optimization::activate_power_plan": "激活切换到指定 GUID 的电源计划（修改系统当前电源方案）",
    "optimization::set_high_performance_power_plan": "切换系统电源计划到高性能模式",
    "optimization::set_pagefile": "修改系统分页文件（虚拟内存）设置，通常需重启后完全生效",
    "optimization::get_pagefile_status": "查询当前分页文件配置与使用情况",
    "optimization::disable_windows_update": "禁用 Windows 自动更新（修改系统服务/注册表策略）",
    "optimization::enable_windows_update": "恢复启用 Windows 自动更新（修改系统服务/注册表策略）",
    "optimization::check_windows_update_state": "查询 Windows 自动更新当前是否被暂停/禁用（只读检查）",
    "optimization::check_defender_state": "查询 Windows Defender 相关保护状态（只读注册表检查）",
    "optimization::restart_graphics_driver": "重启显卡显示驱动（屏幕会短暂黑屏闪烁后恢复）",
    "optimization::kill_wallpaper_engine": "结束 Wallpaper Engine 动态壁纸进程以释放 GPU/CPU 资源",
    "optimization::flush_dns": "刷新清空系统 DNS 解析缓存（修改系统网络缓存状态）",
    "optimization::clean_standby_memory": "清理系统待机内存列表以释放缓存占用",
    "optimization::trim_system_working_set": "修剪系统进程工作集以回收物理内存",
    "optimization::boost_delta_force_priority": "提升三角洲行动进程优先级以优化调度",
    "optimization::boost_delta_force_affinity": "优化三角洲行动进程的 CPU 核心亲和性",
    "network_optimize::get_public_ip": "查询当前网络公网出口 IP 地址",
    "network_optimize::check_network_tweak_states": "检查网络优化项（TCP/DNS/Nagle 等）当前启用状态（只读）",
    "network_optimize::test_dns_latency": "测试常用 DNS 服务器的解析延迟与可用性（只读网络探测）",
    "network_optimize::set_dns_servers": "修改指定网卡的 DNS 服务器地址（写网络配置）",
    "network_optimize::restore_dns_servers": "恢复网卡 DNS 服务器为默认/自动获取设置",
    "network_optimize::clear_dns_cache": "清空系统 DNS 缓存（轻量网络维护，系统会自动重建缓存）",
    "network_optimize::fix_dhcp": "修复网卡 DHCP 自动获取配置",
    "network_optimize::reset_network": "重置系统网络协议栈/套接字配置（高危网络重置，可能需重启且短暂断网）",
    "speedtest::start_speedtest": "开始测速（后台执行上下行带宽测试并推送测速进度）",
    "speedtest::stop_speedtest": "停止正在进行的网速测试",
    "speedtest::is_speedtest_running": "查询当前是否正在运行网速测试",
    "speedtest::get_speedtest_servers": "获取可用的测速服务器节点列表",
    "game_ping::get_current_ping": "获取当前游戏/目标服务器的实时网络延迟（Ping 值）",

    # ---- 系统工具与服务/启动项 ----
    "process_detail::get_process_detail_list": "获取详细进程列表（PID、名称、CPU/内存占用、路径等只读信息）",
    "process_detail::start_process_monitor": "启动后台进程采样监控（内存中采集，供进程页实时展示）",
    "process_detail::stop_process_monitor": "停止后台进程采样监控",
    "service_manager::scan_services": "扫描系统 Windows 服务列表及当前运行/启动类型状态（只读）",
    "service_manager::set_service_start_type": "修改指定 Windows 服务的启动类型或启用状态（系统级服务变更）",
    "service_manager::is_app_admin": "检查当前 NexBox 进程是否拥有管理员权限",
    "startup_manager::scan_startup_items": "扫描开机自启动项（注册表 Run 键、启动文件夹等，只读）",
    "startup_manager::disable_startup_item": "禁用指定开机自启动项（写入系统启动项配置）",
    "startup_manager::enable_startup_item": "启用指定开机自启动项（写入系统启动项配置）",
    "startup_manager::find_startup_key_in_registry": "在注册表中查找启动项对应键值位置（只读查询）",
    "startup_manager::locate_startup_file": "定位启动项对应的本地可执行文件路径（只读查找）",
    "context_menu::scan_context_menu_items": "扫描文件资源管理器右键菜单项（只读扫描）",
    "context_menu::hide_context_menu_item": "隐藏指定资源管理器右键菜单项（写注册表配置）",
    "context_menu::restore_context_menu_item": "恢复之前隐藏的右键菜单项",
    "power_settings::set_power_advanced_setting": "设置电源计划中的高级电源选项（交流/电池值，写系统电源配置）",
    "power_settings::unhide_power_advanced_settings": "取消隐藏 Windows 电源高级选项中默认隐藏的项（写注册表）",
    "auto_start::check_nexbox_auto_start": "查询 NexBox 自身是否已设置开机自启动",
    "auto_start::set_nexbox_auto_start": "设置 NexBox 开机自启动开关及是否最小化启动（写注册表 Run 键）",
    "time_sync::apply_time_offset": "按指定毫秒偏移调整系统时间（修改系统时钟）",
    "time_sync::ntp_query": "向 NTP 服务器查询网络标准时间偏差（只读网络查询，不改时钟）",
    "bsod_log::bsod_collect_evidence": "收集蓝屏 dump 与相关诊断证据信息（只读扫描汇总，不改动系统设置）",
    "utils::sys_info::get_system_locale": "获取当前系统区域语言设置",
    "utils::sys_info::get_system_username": "获取当前 Windows 登录用户名",

    # ---- 联机与网站加速（整组默认 OFF） ----
    "game_tunnel::game_tunnel_get_state": "获取 EasyTier 游戏联机当前状态（是否在房间、节点、连接数等快照）",
    "game_tunnel::game_tunnel_get_config": "获取游戏联机当前配置与自定义游戏列表",
    "game_tunnel::game_tunnel_save_settings": "保存游戏联机设置（写本地配置；不立即启动联机）",
    "game_tunnel::game_tunnel_save_custom_games": "保存联机自定义游戏端口/协议配置列表（写本地配置）",
    "game_tunnel::game_tunnel_prepare": "检查并下载/准备联机所需 EasyTier 组件环境（会下载组件文件）",
    "game_tunnel::game_tunnel_start_host": "创建 EasyTier 联机主机房间（启动本地虚拟局域网节点，按游戏/端口/协议参数建房）",
    "game_tunnel::game_tunnel_start_join": "通过邀请文本（invite_text）加入他人的 EasyTier 联机房间",
    "game_tunnel::game_tunnel_stop": "停止当前游戏联机会话并退出虚拟局域网房间",
    "game_tunnel::game_tunnel_remove_firewall_rules": "删除游戏联机创建的 Windows 防火墙规则（移除放行规则）",
    "game_tunnel::game_tunnel_probe_port": "探测指定本地/目标端口的可达性（只读网络探测）",
    "game_tunnel::game_tunnel_diagnostics": "执行联机环境诊断（组件就绪状态、防火墙规则、近期日志，只读诊断）",
    "website_acceleration::website_acceleration_get_catalog": "获取网站加速支持的站点目录列表",
    "website_acceleration::website_acceleration_get_status": "获取网站加速当前运行状态（是否开启、证书/代理状态等）",
    "website_acceleration::website_acceleration_is_admin": "检查网站加速模块当前是否具备管理员权限",
    "website_acceleration::website_acceleration_start": "启动网站加速：安装/启用本地根证书与本地代理并修改 hosts（会独占 80/443 端口并改系统网络配置）",
    "website_acceleration::website_acceleration_stop": "停止网站加速并恢复 hosts/代理设置（建议停止前确认当前加速状态）",
    "website_acceleration::website_acceleration_probe": "探测加速目标站点连通性与延迟（只读 HTTP 探测，不改配置）",
    "website_acceleration::website_acceleration_remove_certificate": "移除网站加速安装的本地根证书（写系统证书存储）",
    "nic_aggregation::nic_aggregation_get_state": "获取网卡聚合状态、配置、网卡列表与现有系统代理信息（只读）",
    "nic_aggregation::nic_aggregation_save_config": "保存网卡聚合配置（所选网卡与权重、系统代理/TUN 模式、调度策略、系统代理接管开关，写本地配置）",
    "nic_aggregation::nic_aggregation_start": "启动网卡聚合：校验配置与网卡并启动本地聚合代理；系统代理模式可按需接管 Windows 系统代理，TUN 模式会启动虚拟网卡接管系统流量（修改系统网络设置，需管理员权限）",
    "nic_aggregation::nic_aggregation_stop": "停止网卡聚合：关闭 TUN 虚拟网卡与本地代理，按所有权校验恢复系统代理设置",
    "nic_aggregation::nic_aggregation_check_adapters": "逐网卡执行线路体检：使用每张卡自己的 DNS 与出接口测试目标连通性与延迟（只读网络探测）",

    # ---- 存储与磁盘 ----
    "storage_scan::scan_junk_categories": "扫描可清理的垃圾文件分类及各类可释放大小（只读扫描，不删除文件）",
    "storage_scan::scan_large_files": "扫描指定磁盘的大文件排行并实时推送扫描进度（只读扫描）",
    "storage_scan::cancel_large_file_scan": "取消正在进行的大文件扫描任务",
    "storage_scan::reveal_large_file": "在 Windows 资源管理器中定位并选中指定大文件",
    "storage_scan::get_drive_list": "获取本机磁盘驱动器列表（盘符与容量概况）",
    "storage_scan::update_winapp2_rules": "在线更新 Winapp2 清理规则库到本地数据目录（下载写盘并推送进度）",
    "storage_clean::scan_storage_items": "扫描存储清理页可清理项目列表（只读扫描）",
    "disk_optimize::optimize_disk": "对指定磁盘执行优化（SSD TRIM / HDD 碎片整理，耗时系统级磁盘操作）",
    "disk_speed_test::disk_speed_test_start": "开始磁盘读写测速（会在目标盘短暂写入测试文件并自动清理，非纯只读）",
    "disk_speed_test::disk_speed_test_stop": "停止正在进行的磁盘测速并清理临时测试文件",
    "disk_speed_test::disk_speed_test_running": "查询磁盘测速是否正在运行",
    "advanced::get_storage_sizes": "查询应用缓存目录与用户数据目录占用大小（字节，只读）",
    "advanced::clear_cache": "清除应用缓存目录（图标/图片等缓存文件，不含 WebView2 数据与封面缓存），返回释放字节数",
    "ai_tool_cleaner::scan_ai_tool_caches": "扫描本机常见 AI 工具的可清理缓存占用（只读扫描）",
    "shader_cache::scan_shader_caches": "扫描显卡驱动着色器缓存目录占用（只读扫描）",
    "shader_cache::clean_shader_cache": "清理显卡驱动着色器缓存（删除缓存文件，下次游戏会重新编译着色器）",
    "pso_cache::pso_detect": "自动检测《三角洲行动》PSO 缓存目录位置（只读探测）",
    "pso_cache::pso_scan": "扫描 PSO 缓存目录文件统计信息（只读，不做任何改动）",

    # ---- 下载、社区与第三方工具 ----
    "downloader::download_file": "从指定 URL 下载文件到下载目录（写入磁盘，推送 download-progress 进度事件）",
    "downloader::download_update": "下载应用新版本更新包（受静默下载开关与取消状态影响，写入磁盘）",
    "downloader::open_installer": "运行指定的本地安装包/可执行文件（启动外部程序）",
    "downloader::cancel_download": "取消当前正在进行的下载任务",
    "downloader::reset_download_cancel": "重置下载取消标志以便开始新的下载",
    "download_accelerator::accel_start": "创建并启动多线程加速下载任务（url 必填，可选文件名/保存目录/分段数）",
    "download_accelerator::accel_pause": "暂停指定的加速下载任务",
    "download_accelerator::accel_resume": "恢复已暂停的加速下载任务",
    "download_accelerator::accel_cancel": "取消并移除指定的加速下载任务",
    "download_accelerator::accel_list": "列出当前全部加速下载任务及进度状态（只读）",
    "download_accelerator::accel_open_file": "用系统默认方式打开已下载的文件（若为可执行安装包会直接运行，SystemWrite）",
    "community_tools::get_community_tools": "获取社区工具列表（支持缓存）",
    "community_tools::install_community_tool": "下载并安装指定社区工具包到本地工具目录（下载解压写盘）",
    "community_tools::run_community_tool": "启动运行已安装的社区工具可执行文件（拉起外部进程）",
    "community_tools::submit_community_tool": "提交社区工具收录申请到远端服务（会发送网络写请求）",
    "community_tools::gitcode_logout": "退出社区模块的 GitCode 账号登录并清除本地令牌",
    "thirdparty_tools::get_thirdparty_tools": "获取第三方工具目录列表",
    "thirdparty_tools::download_tool": "下载第三方工具安装包/便携包到本地目录（写盘并推送进度事件）",
    "thirdparty_tools::open_tool_installer": "运行第三方工具安装包（拉起外部安装程序）",
    "thirdparty_tools::run_tool": "启动已安装的第三方工具（拉起外部可执行文件）",

    # ---- 应用、驱动与运行库 ----
    "app_manager::list_installed_apps": "列出系统已安装应用（名称、版本、发布者、安装位置与卸载命令等）",
    "app_manager::open_app": "启动打开指定的已安装应用（拉起外部程序进程，SystemWrite）",
    "app_manager::get_app_icons": "批量提取已安装应用的图标数据",
    "runtime_repair::repair_runtime": "下载并修复安装指定的系统运行库（VC++/.NET 等，会运行安装程序并写盘）",
    "runtime_repair::get_runtime_statuses": "检测各常见系统运行库的安装状态与版本（只读）",
    "dotnet_completion::dotnet_completion_scan": "扫描系统已安装的 .NET 运行时/SDK 版本（只读扫描）",
    "dotnet_completion::dotnet_completion_install": "下载并安装缺失的 .NET 运行时组件（写盘并运行安装）",
    "dotnet_completion::dotnet_completion_download_only": "仅下载 .NET 运行时安装包到本地并在资源管理器定位（写盘，不执行安装）",
    "pawnio_driver::check_pawnio_status": "检查 PawnIO 驱动是否已安装及运行状态（只读）",
    "pawnio_driver::install_pawnio_driver": "安装 PawnIO 硬件访问内核驱动（系统级驱动安装，需管理员权限）",
    "gpu_rename::apply_gpu_rename": "修改显卡在系统中的显示名称（写注册表设备描述，重启/刷新后生效）",
    "gpu_rename::restore_gpu_name": "从备份恢复显卡原始显示名称（写回注册表）",
    "cpu_rename::apply_cpu_rename": "修改 CPU 在系统中的显示名称（写注册表）",
    "cpu_rename::restore_cpu_name": "恢复 CPU 原始显示名称",
    "nvapi::set_nvidia_setting": "修改指定 NVIDIA 驱动配置项（写 NVAPI/驱动配置）",
    "nvapi::set_nvidia_display_resolution": "修改指定 NVIDIA 显示器分辨率与刷新率（立即改变显示模式）",
    "nvapi::reset_nvidia_settings": "重置 NVIDIA 驱动设置到默认状态（清除自定义配置）",
    "nvapi::diagnose_nvapi": "诊断 NVAPI 动态库加载与导出函数可用性（只读诊断）",
    "nvidia_driver_download::fetch_nvidia_drivers": "获取 NVIDIA 显卡驱动版本目录列表（网络查询，带本地缓存）",
    "nvidia_driver_download::detect_current_nvidia_gpu": "检测当前 NVIDIA GPU 型号以匹配驱动系列（只读探测）",
    "vac_repair::run_vac_repair": "运行 Steam VAC 修复流程（修改防火墙规则与服务配置，输出日志事件）",
    "vac_repair::get_vac_repair_status": "查询 VAC 修复任务当前运行状态",

    # ---- 音乐、EQ 与播放控制 ----
    "music_api::music_search": "在网易云音乐搜索歌曲（keywords 为搜索关键词，limit 可选限制返回条数）",
    "music_api::music_song_url": "获取网易云音乐歌曲播放地址 URL（可按 quality 指定音质）",
    "music_api::music_lyric": "获取网易云音乐歌曲歌词文本（LRC）",
    "music_api::music_login_qr_key": "获取网易云扫码登录的 unikey（仅取 key，不写 cookie）",
    "music_api::music_login_qr_create": "用 unikey 生成网易云登录二维码内容（仅生成二维码，不写登录态）",
    "music_api::music_login_qr_check": "轮询网易云扫码登录状态；扫码成功时会写入并保存登录 cookie（SystemWrite）",
    "music_api::music_login_cookie": "使用用户提供的 Cookie 字符串登录网易云账号（写入本地 cookie 存储）",
    "music_api::music_logout": "退出网易云音乐登录并清除本地保存的登录凭据",
    "music_api::music_like": "点赞/取消点赞（红心）网易云歌曲（写入云端账号收藏状态）",
    "music_api::music_playlist_subscribe": "收藏或取消收藏网易云歌单（写入云端账号歌单数据）",
    "music_api::music_send_comment": "向网易云歌曲发送评论（发布公开/云端写请求）",
    "music_api::music_get_login_statuses": "批量查询多个音乐平台的当前登录状态（只读）",
    "music_api::music_get_playback_source": "查询当前默认音乐播放源平台",
    "music_api::music_switch_provider": "切换默认音乐播放源平台并持久保存到本地存储",
    "music_api::music_open_login_window": "打开指定音乐平台的扫码/账号登录窗口",
    "music_api::kugou_concept::kugou_concept_qr_get": "获取酷狗概念版登录二维码内容（仅取二维码，不写 cookie）",
    "music_api::kugou_concept::kugou_concept_qr_check": "轮询酷狗概念版扫码登录结果，成功后写入登录 cookie（SystemWrite）",
    "music_api::qishui::qishui_qr_get": "获取汽水音乐登录二维码内容（仅取二维码，不写 cookie）",
    "music_api::qishui::qishui_qr_check": "轮询汽水音乐扫码登录结果，成功后写入登录 cookie（SystemWrite）",
    "music_api::qishui::qishui_status": "查询汽水音乐当前登录状态（只读）",
    "music_api::qishui::qishui_deps_status": "检测汽水音乐签名依赖是否就绪（只读探测，不触发下载）",
    "music_api::qishui::qishui_deps_download": "下载并安装汽水音乐签名依赖包（node.exe 与相关原生模块，写盘）",
    "music_player::commands::music_play_file": "播放本地音频文件（可附带曲目元数据与起始毫秒位置）",
    "music_player::commands::music_play_url": "播放网络音频 URL（可附带曲目元数据与起始毫秒位置）",
    "music_player::commands::music_pause": "暂停当前本地音乐播放",
    "music_player::commands::music_resume": "恢复播放已暂停的本地音乐",
    "music_player::commands::music_toggle": "切换本地音乐播放/暂停状态",
    "music_player::commands::music_seek": "跳转当前播放进度到指定毫秒位置 position_ms",
    "music_player::commands::music_set_volume": "设置本地播放器音量（level 音量级别）",
    "music_player::commands::music_stop": "停止本地音乐播放并清空当前播放进度",
    "music_player::commands::music_state": "获取本地播放器当前快照（曲目、进度、音量、播放状态，只读）",
    "smtc::smtc_update_state": "同步更新系统媒体传输控制（SMTC）显示状态",
    "smtc::smtc_clear": "清除系统媒体控制（SMTC）当前会话显示",
    "external_player::external_player_state": "读取最近一次缓存的外部播放器状态（只读）",
    "external_player::external_control": "向外部播放器发送控制指令（action：play-pause/prev/next/seek，value_ms 用于 seek）",
    "music::get_music_files": "扫描并获取本地音乐库音频文件列表",
    "music::get_local_lyric": "获取本地音乐文件对应的本地歌词内容",
    "music::import_local_music": "导入本地音乐文件到应用音乐库目录（复制/写入文件）",
    "music::import_local_music_folder": "导入整个本地音乐文件夹到音乐库（批量复制/写入文件）",
    "music::verify_local_covers": "检查并补全缺失的本地歌曲封面缓存（会生成/下载封面缓存文件）",
    "audio_eq::list_audio_devices": "列出系统可用音频播放/录制设备",
    "audio_eq::get_eq_presets": "获取音效均衡器（EQ）预设列表",
    "audio_eq::apply_eq_preset": "把指定 EQ 预设应用到当前运行的 EQ 引擎（实时调整频段参数）",
    "audio_eq::update_eq_bands": "更新当前 EQ 引擎的频段参数（实时生效）",
    "audio_eq::update_eq_preamp": "设置 EQ 引擎前置增益（实时生效）",
    "audio_eq::save_eq_preset": "保存新的 EQ 预设到本地预设文件（写盘）",
    "audio_eq::delete_eq_preset": "删除指定的用户 EQ 预设文件（不可恢复预设文件本身）",
    "audio_eq::start_eq_engine": "启动 EQ 音频引擎并切换/接管默认音频设备路由（写临时状态文件）",
    "audio_eq::stop_eq_engine": "停止 EQ 音频引擎并恢复之前的默认音频设备（写临时状态文件）",
    "media_keys::set_media_keys_enabled": "开启或关闭全局媒体键拦截转发开关",

    # ---- 悬浮框、准心与滤镜 ----
    "overlay_panel::start_overlay_panel": "启动硬件监控悬浮框并显示在屏幕上",
    "overlay_panel::stop_overlay_panel": "停止并关闭硬件监控悬浮框",
    "overlay_panel::toggle_overlay_panel": "切换硬件监控悬浮框显示/隐藏状态",
    "overlay_panel::get_overlay_panel_status": "查询悬浮框当前是否开启及运行状态",
    "overlay_panel::get_overlay_current_settings": "获取悬浮框当前外观与显示项配置",
    "overlay_panel::update_overlay_settings": "更新悬浮框外观/显示项等本地设置（即时刷新外观）",
    "vertical_overlay::start_vertical_overlay": "启动竖版/歌词悬浮窗显示",
    "vertical_overlay::stop_vertical_overlay": "停止并关闭竖版悬浮窗",
    "crosshair::toggle_crosshair": "切换屏幕准心显隐状态",
    "crosshair::get_crosshair_status": "查询屏幕准心当前是否开启",
    "crosshair::update_crosshair_settings": "更新屏幕准心样式、颜色、大小等外观设置",
    "display_filter::enable_filter": "开启屏幕色彩/护眼滤镜效果",
    "display_filter::disable_filter": "关闭屏幕色彩/护眼滤镜效果（恢复默认色温/伽马）",
    "display_filter::toggle_filter": "切换屏幕滤镜开关状态",
    "display_filter::apply_preset": "应用指定屏幕滤镜预设到当前显示器（is_active 控制是否立即启用）",
    "display_filter::set_filter_settings": "设置屏幕滤镜色温/亮度/对比度/饱和度/Gamma 参数（可持久保存 persist）",
    "display_filter::download_icc_tools": "下载 ICC 色彩配置文件工具包到本地（写盘并推送进度事件）",
    "island_window::set_dynamic_island_enabled": "开启或关闭桌面灵动岛窗口",
    "autoclicker::autoclicker_get_status": "获取鼠标连点器当前开关状态与参数",
    "autoclicker::autoclicker_start": "启动鼠标自动连点",
    "autoclicker::autoclicker_stop": "停止鼠标自动连点",
    "autoclicker::autoclicker_toggle": "切换鼠标自动连点启停状态",

    # ---- 游戏工具 ----
    "steam::get_steam_games": "获取本机 Steam 游戏库已安装游戏列表",
    "steam::get_steam_libraries": "获取 Steam 游戏库文件夹位置列表",
    "steam::launch_steam_client": "启动本机 Steam 客户端",
    "steam::launch_steam_game": "通过 Steam 启动指定 AppID 的游戏",
    "steam::install_steam_game": "触发 Steam 安装指定游戏（拉起 Steam 下载安装流程）",
    "steam::open_steam_store_page": "在浏览器中打开指定游戏的 Steam 商店页面",
    "steam::open_game_folder": "在资源管理器中打开指定 Steam 游戏的安装目录",
    "steam::switch_steam_account": "切换 Steam 登录账号：关闭 Steam、改写 loginusers.vdf 后重新启动 Steam（SystemWrite）",
    "delta_force::get_delta_passwords": "获取《三角洲行动》各地图当日密码/摩斯密码数据",
    "delta_force::get_weapon_codes": "获取《三角洲行动》武器改装码/配置码数据",
    "delta_force::apply_dlss_model_preset": "应用三角洲行动 DLSS 模型预设（写驱动/游戏配置，SystemWrite）",
    "game_mode::game_mode_get_status": "查询游戏模式当前运行与生效状态",
    "game_mode::game_mode_get_config": "获取游戏模式当前配置",
    "game_mode::game_mode_set_preset": "设置并切换到指定游戏模式预设（会调整系统电源/优化策略，SystemWrite）",
    "game_mode::game_mode_set_auto": "设置游戏模式自动检测开关（写入配置并调整策略）",
    "game_launcher::launch_game": "启动指定路径的本地游戏（通过 explorer.exe 以普通桌面权限拉起）",

    # ---- 界面、托盘与生命周期外的宿主设置 ----
    "hotkey::get_hotkeys_enabled_cmd": "查询全局快捷键总开关是否启用",
    "hotkey::set_hotkeys_enabled_cmd": "开启或关闭全局快捷键总开关（即时生效并保存）",
    "main_window::set_memory_saving_mode": "设置主窗口内存节省模式开关（隐藏时释放 WebView 内存）",
    "main_window::get_memory_saving_mode": "查询主窗口内存节省模式是否开启",
    "main_window::main_window_ready": "标记主窗口前端已就绪并完成初始拉起/状态同步",
    "tray::minimize_to_tray": "将主窗口最小化隐藏到系统托盘（需要主窗口句柄上下文）",
    "tray::show_window": "显示并聚焦主窗口（从托盘/隐藏状态恢复，需要窗口上下文）",
    "tray::get_close_behavior": "查询点击关闭按钮的行为配置（最小化到托盘/退出）",
    "tray::set_close_behavior": "设置点击关闭按钮时的行为（最小化到托盘或直接退出）",
    "tray::get_dont_ask_again": "查询关闭确认弹窗的“不再询问”勾选状态",
    "tray::set_dont_ask_again": "设置关闭确认弹窗的“不再询问”标记",
    "feature_flags::feature_flags_status": "获取功能开关（Feature Flags）当前状态",
    "feature_flags::feature_flags_query": "查询指定功能开关当前是否开启",
    "feature_flags::feature_flags_set": "设置指定功能开关的值（写本地持久化配置）",
    "feature_flags::feature_flags_reset": "重置功能开关为默认状态（写本地持久化配置）",
    "is_autostart_mode": "查询当前应用是否以开机自启动模式运行（只读）",
    "open_mood_window": "打开桌面心情/状态小组件窗口",
    "set_lyrics_webview_memory_level": "设置桌面歌词 WebView 内存回收级别",

    # ---- 远程接入与剪贴板（默认 OFF 组，安全敏感） ----
    "remote_access::cmd_get_remote_access": "获取远程接入状态、监听信息与已配对设备（只读；工具输出会剔除 pairing_code 配对码）",
    "remote_access::cmd_enable_remote_access": "开启或关闭手机远程接入局域网服务（开启会绑定 0.0.0.0 并添加防火墙规则，整组默认 OFF）",
    "remote_access::cmd_list_paired_devices": "列出已配对的远程设备列表（只读）",
    "remote_access::cmd_list_pair_requests": "列出待处理的远程配对请求（只读）",
    "remote_access::cmd_resolve_pair_request": "批准或拒绝指定的远程配对请求（approve=true 批准配对）",
    "remote_access::cmd_revoke_device": "撤销指定已配对设备的信任授权（解除配对）",
    "remote_access::cmd_rotate_pairing_code": "重新生成远程接入配对码（旧配对码失效）",
    "remote_access::clipboard_sync::cmd_get_clipboard_sync": "获取远程剪贴板同步开关状态（只读）",
    "remote_access::clipboard_sync::cmd_set_clipboard_sync": "开启或关闭远程剪贴板双向同步（允许远端读写本机剪贴板）",
    "remote_access::transfer::cmd_transfer_list": "查询与远程设备互传文件的列表状态（只读）",
    "remote_access::transfer::cmd_transfer_add_files": "把本地文件加入向远程设备发送的传输队列",
    "remote_access::transfer::cmd_transfer_save_file": "把收到的远程文件另存为到指定目标路径（写盘复制文件）",
    "remote_access::transfer::cmd_transfer_remove": "从互传列表移除指定文件传输条目",
    "remote_access::transfer::cmd_transfer_unsaved_count": "查询尚未另存为到本地的接收文件数量（只读）",

    # ---- 资讯与项目信息 ----
    "ads::get_ads": "获取应用广告位配置（优先内存缓存，其次远端配置）",
    "ads::get_ad_image": "下载指定广告图片到本地缓存并返回文件路径",
    "announcement::get_announcements": "获取项目公告列表",
    "announcement::get_important_announcements": "获取重要公告列表",
    "qq_group::get_qq_groups": "获取官方 QQ 交流群信息列表",
    "contributor::get_contributors": "获取项目贡献者名单",
    "sponsor::get_sponsors": "获取项目赞助者名单",
    "thanks::get_thanks": "获取特别鸣谢名单",
}


HOTKEY_TARGET_ZH = {
    "music_next": "下一曲",
    "music_playpause": "播放/暂停",
    "music_prev": "上一曲",
    "overlay": "悬浮框",
    "filter": "屏幕滤镜",
    "crosshair": "准心",
    "autoclicker": "连点器",
    "lyrics_btn": "桌面歌词按钮",
}


def domain_desc(canonical: str, bare: str, group: str) -> str | None:
    """领域中文模板：hotkey 热键映射 + music_api 平台/动词名词映射。"""
    if canonical.startswith("hotkey::"):
        if bare in ("get_hotkeys_enabled_cmd", "set_hotkeys_enabled_cmd"):
            return None
        m = re.match(r"^(get|set)_(.+)_hotkey(_enabled)?$", bare)
        if m:
            action, target_key, enabled_suffix = m.group(1), m.group(2), m.group(3)
            label = HOTKEY_TARGET_ZH.get(target_key)
            if label:
                if action == "get":
                    return f"查询{label}快捷键是否启用" if enabled_suffix else f"获取{label}快捷键组合设置"
                return f"设置{label}快捷键启用/禁用开关" if enabled_suffix else f"设置{label}的全局快捷键组合（持久保存并重新注册）"
        return None

    if canonical.startswith("music_api::"):
        platforms = (
            ("kugou_concept_", "酷狗概念版"),
            ("qishui_", "汽水音乐"),
            ("kugou_", "酷狗音乐"),
            ("migu_", "咪咕音乐"),
            ("qq_", "QQ音乐"),
            ("music_", "网易云音乐"),
        )
        for pref, plat in platforms:
            if bare.startswith(pref):
                rest = bare[len(pref):]
                simple = {
                    "login_status": f"查询{plat}账号登录状态（只读）",
                    "login_statuses": f"批量查询{plat}账号登录状态（只读）",
                    "status": f"查询{plat}账号登录状态（只读）",
                    "qr_get": f"获取{plat}登录二维码内容（仅生成二维码，不写登录 cookie）",
                    "login_qr_key": f"获取{plat}扫码登录 key（仅生成标识，不写 cookie）",
                    "login_qr_create": f"创建{plat}扫码登录二维码（仅生成二维码，不写 cookie）",
                    "lyric": f"获取{plat}歌曲歌词（LRC 文本）",
                    "song_url": f"获取{plat}歌曲播放地址 URL",
                    "mv_url": f"获取{plat} MV 播放地址 URL",
                    "search": f"在{plat}搜索歌曲",
                    "artist_search": f"在{plat}搜索歌手",
                    "playlist_search": f"在{plat}搜索歌单",
                    "search_artists": f"在{plat}搜索歌手",
                    "search_playlists": f"在{plat}搜索歌单",
                    "artist_songs": f"获取{plat}歌手的歌曲列表",
                    "artist_albums": f"获取{plat}歌手的专辑列表",
                    "artist_mvs": f"获取{plat}歌手的 MV 列表",
                    "artist_detail": f"获取{plat}歌手详情",
                    "album_detail": f"获取{plat}专辑详情",
                    "user_playlists": f"获取{plat}用户的歌单列表",
                    "user_playlist": f"获取{plat}指定用户的歌单列表",
                    "playlist_tracks": f"获取{plat}歌单全部曲目列表",
                    "playlist_tracks_range": f"按区间分页获取{plat}歌单曲目",
                    "playlist_info_with_track_ids": f"获取{plat}歌单详情及完整曲目 ID 列表",
                    "playlist_detail": f"获取{plat}歌单详情",
                    "rank_list": f"获取{plat}排行榜列表",
                    "rank_songs": f"获取{plat}指定排行榜的歌曲列表",
                    "liked_hashes": f"查询{plat}红心歌曲 hash/ID 列表（只读）",
                    "liked_tracks": f"获取{plat}红心收藏曲目列表（只读）",
                    "likelist": f"获取{plat}红心歌单列表（只读）",
                    "guess_like": f"获取{plat}猜你喜欢推荐歌曲",
                    "recommend_playlists": f"获取{plat}推荐歌单列表",
                    "qq_recommend_playlists": f"获取{plat}推荐歌单列表",
                    "recommend_songs": f"获取{plat}推荐歌曲列表",
                    "recommend_resource": f"获取{plat}推荐歌单资源",
                    "personalized": f"获取{plat}个性化推荐内容",
                    "simi_song": f"获取{plat}相似歌曲推荐",
                    "song_comments": f"获取{plat}歌曲评论列表（只读）",
                    "feed": f"获取{plat}推荐 feed 歌曲流",
                    "feed_modes": f"获取{plat}推荐 feed 模式列表",
                    "login_cookie": f"使用 Cookie 登录{plat}账号（写入本地登录凭据，SystemWrite）",
                    "logout": f"退出{plat}账号登录并清除本地凭据（SystemWrite）",
                }
                return simple.get(rest)
        return None
    return None


# ---------------------------------------------------------------------------
# §9.2 Rust 词法掩码：等长、换行位置完全不变
# ---------------------------------------------------------------------------

_RAW_PREFIX_RE = re.compile(r'(?:br|r)(#*)"')
_CHAR_LIT_RE = re.compile(r"'(?:\\.|[^\\'\n])'")


def mask_noncode(text: str) -> str:
    n = len(text)
    out = list(text)

    def blank(a: int, b: int) -> None:
        # 原地批量替换切片：保留换行，其余字符置空格
        if b > a:
            out[a:b] = ["\n" if ch == "\n" else " " for ch in text[a:b]]

    i = 0
    while i < n:
        c = text[i]
        # 1. 行注释 // 到 \n
        if c == "/" and i + 1 < n:
            c1 = text[i + 1]
            if c1 == "/":
                j = text.find("\n", i + 2)
                if j == -1:
                    j = n
                blank(i, j)
                i = j
                continue
            # 块注释 /* ... */ 支持嵌套
            if c1 == "*":
                depth = 1
                j = i + 2
                while j < n and depth > 0:
                    if text[j] == "/" and j + 1 < n and text[j + 1] == "*":
                        depth += 1
                        j += 2
                    elif text[j] == "*" and j + 1 < n and text[j + 1] == "/":
                        depth -= 1
                        j += 2
                    else:
                        j += 1
                blank(i, j)
                i = j
                continue

        # 2. raw 字符串 r"..." / r#"..."# / br"..." / br#"..."#
        if c == "r" or (c == "b" and i + 1 < n and text[i + 1] == "r"):
            prev_ok = i == 0 or not (text[i - 1].isalnum() or text[i - 1] == "_")
            if prev_ok:
                m = _RAW_PREFIX_RE.match(text, i)
                if m:
                    closer = '"' + m.group(1)
                    end = text.find(closer, m.end())
                    j = n if end == -1 else end + len(closer)
                    blank(i, j)
                    i = j
                    continue

        # 3. 普通字符串 "..." 与 b"..."
        if c == '"' or (c == "b" and i + 1 < n and text[i + 1] == '"'):
            j = i + (2 if c == "b" else 1)
            while j < n:
                ch = text[j]
                if ch == "\\":
                    j += 2
                    continue
                if ch == '"':
                    j += 1
                    break
                j += 1
            blank(i, min(j, n))
            i = j
            continue

        # 4. 字符字面量 vs 生命周期
        if c == "'":
            m = _CHAR_LIT_RE.match(text, i)
            if m:
                j = m.end()
                out[i:j] = " " * (j - i)
                i = j
                continue

        i += 1

    res = "".join(out)
    assert len(res) == n and res.count("\n") == text.count("\n")
    return res


def rust_str(s: str) -> str:
    """转成合法 Rust 普通字符串字面量（含首尾双引号；控制字符用 \\u{xx} 花括号形式）。"""
    parts = ['"']
    for ch in s:
        if ch == "\\":
            parts.append("\\\\")
        elif ch == '"':
            parts.append('\\"')
        elif ch == "\n":
            parts.append("\\n")
        elif ch == "\r":
            parts.append("\\r")
        elif ch == "\t":
            parts.append("\\t")
        elif ord(ch) < 0x20:
            parts.append(f"\\u{{{ord(ch):x}}}")
        else:
            parts.append(ch)
    parts.append('"')
    return "".join(parts)


def _self_test_internals() -> None:
    sample = (
        "/* outer /* inner */ still */ fn keep<'a>(s: &'a str) -> &'static str {\n"
        "    let a = r\"\\?\\\" \"; let b = r#\"hash\"inside\"#; let c = br#\"raw\"#;\n"
        "    let ch1 = '\"'; let ch2 = '\\''; let ch3 = '\\\\'; let ch4 = '中'; let life = 'outer;\n"
        "    let u = \"http://a.com/* not comment */\"; let bs = b\"x\\\"y\";\n"
        "    pub struct Demo { pub v: u32 } // trailing comment\n"
        "}\n"
    )
    clean = mask_noncode(sample)
    assert len(clean) == len(sample)
    assert clean.count("\n") == sample.count("\n")
    assert "fn keep<'a>(s: &'a str) -> &'static str" in clean
    assert "pub struct Demo { pub v: u32 }" in clean
    assert "'outer;" in clean
    assert '"' not in clean
    assert "comment" not in clean and "http" not in clean and "inner" not in clean
    assert _CHAR_LIT_RE.search(clean) is None

    tricky = '中文 "引号" \\反斜杠\n换行\r回车\t制表\x00\x01\x1f'
    lit = rust_str(tricky)
    assert "\\u0000" not in lit and "\\u{0}" in lit and "\\u{1f}" in lit
    assert "\\u{0}" in lit and "\\u{1}" in lit
    # 简易 Rust 字面量解码回验
    body = lit[1:-1]
    decoded_chars = []
    k = 0
    while k < len(body):
        ch = body[k]
        if ch != "\\":
            decoded_chars.append(ch)
            k += 1
            continue
        nxt = body[k + 1]
        if nxt == "n":
            decoded_chars.append("\n")
            k += 2
        elif nxt == "r":
            decoded_chars.append("\r")
            k += 2
        elif nxt == "t":
            decoded_chars.append("\t")
            k += 2
        elif nxt == "\\":
            decoded_chars.append("\\")
            k += 2
        elif nxt == '"':
            decoded_chars.append('"')
            k += 2
        elif nxt == "u":
            close = body.index("}", k + 3)
            assert body[k + 2] == "{"
            decoded_chars.append(chr(int(body[k + 3:close], 16)))
            k = close + 1
        else:
            raise AssertionError(f"unexpected rust escape \\{nxt}")
    assert "".join(decoded_chars) == tricky

    # split_segments 在掩码字符串场景下必须保留完整原始区间（防止 rstrip/lstrip 把被掩码字面量裁掉）
    s_clean = mask_noncode('a = "x", rename_all = "camelCase", default')
    s_segs = split_segments(s_clean)
    s_raw_parts = ['a = "x", rename_all = "camelCase", default'[a:b].strip() for a, b in s_segs]
    assert s_raw_parts == ['a = "x"', 'rename_all = "camelCase"', "default"], s_raw_parts

    serde_got = parse_serde_attrs(['#[serde(rename_all = "camelCase", default)]', '#[serde(default = "foo")]'])
    assert serde_got.get("rename_all") == "camelCase" and serde_got.get("default") is True, serde_got
    serde_f = parse_serde_attrs(['#[serde(rename = "auto_optimize", skip)]', '#[serde(flatten)]'])
    assert serde_f.get("rename") == "auto_optimize" and serde_f.get("skip") is True and serde_f.get("flatten") is True, serde_f
    assert apply_rename_all("last_port", "camelCase") == "lastPort"
    assert apply_rename_all("AboveNormal", "lowercase") == "abovenormal"
    assert apply_rename_all("AboveNormal", "kebab-case") == "above-normal"


# ---------------------------------------------------------------------------
# 通用括号配对 / 顶层切分 / serde 与属性解析
# ---------------------------------------------------------------------------

def match_pair(s: str, pos: int, open_ch: str, close_ch: str) -> int:
    if pos < 0 or pos >= len(s) or s[pos] != open_ch:
        return -1
    depth = 0
    for i in range(pos, len(s)):
        ch = s[i]
        if ch == open_ch:
            depth += 1
        elif ch == close_ch:
            depth -= 1
            if depth == 0:
                return i
    return -1


def split_top(s: str, sep: str = ",") -> list[str]:
    parts = []
    for a, b in split_segments(s, sep):
        parts.append(s[a:b].strip())
    return parts


def split_segments(s: str, sep: str = ",") -> list[tuple[int, int]]:
    """按顶层分隔符返回精确区间 [start, end)（不对 clean 做 strip 截断长度，避免把被掩码字符串首尾空格误裁）。"""
    out = []
    start = 0
    d = sq = angle = brace = 0
    for i, ch in enumerate(s):
        if ch == "(":
            d += 1
        elif ch == ")":
            d = max(0, d - 1)
        elif ch == "[":
            sq += 1
        elif ch == "]":
            sq = max(0, sq - 1)
        elif ch == "{":
            brace += 1
        elif ch == "}":
            brace = max(0, brace - 1)
        elif ch == "<":
            angle += 1
        elif ch == ">":
            angle = max(0, angle - 1)
        elif ch == sep and d == 0 and sq == 0 and angle == 0 and brace == 0:
            if s[start:i].strip():
                out.append((start, i))
            start = i + 1
    if s[start:].strip():
        out.append((start, len(s)))
    return out


def strip_meta(seg_raw: str, seg_cl: str) -> tuple[list[str], list[str], int]:
    """从片段开头依次消费 /// 文档行与 #[...] 属性块，返回 (attrs, doc_lines, rest_offset)。"""
    attrs: list[str] = []
    docs: list[str] = []
    i = 0
    n = len(seg_cl)
    while i < n:
        while i < n and seg_cl[i].isspace():
            i += 1
        if i >= n:
            break
        if seg_raw.startswith("///", i) and not seg_raw.startswith("////", i):
            j = seg_raw.find("\n", i)
            if j == -1 or j > n:
                j = n
            docs.append(seg_raw[i + 3:j].strip())
            i = j
            continue
        if seg_cl[i] == "#":
            j = i + 1
            while j < n and seg_cl[j].isspace():
                j += 1
            if j < n and seg_cl[j] == "[":
                end = match_pair(seg_cl, j, "[", "]")
                if end != -1:
                    attrs.append(seg_raw[i:end + 1])
                    i = end + 1
                    continue
        break
    return attrs, docs, i


def collect_prefix_attrs_docs(raw: str, clean: str, pos: int) -> tuple[list[str], list[str]]:
    """从定义起始位置所在行向上收集紧邻的属性块与 /// 文档（跳过空行以外中断）。"""
    line_start = clean.rfind("\n", 0, pos) + 1
    cursor = line_start
    attrs_rev: list[str] = []
    doc_lines_rev: list[str] = []
    while cursor > 0:
        prev_nl = clean.rfind("\n", 0, cursor - 1)
        pl_s = prev_nl + 1
        pl_e = cursor - 1
        raw_st = raw[pl_s:pl_e].strip()
        clean_st = clean[pl_s:pl_e].strip()
        if raw_st.startswith("///") and not raw_st.startswith("////") and not clean_st:
            doc_lines_rev.append(raw_st[3:].strip())
            cursor = pl_s
            continue
        if not clean_st:
            break
        bpos = None
        depth = 0
        for k in range(pl_e - 1, pl_s - 1, -1):
            ch = clean[k]
            if ch == "]":
                depth += 1
            elif ch == "[":
                depth -= 1
                if depth == 0:
                    bpos = k
                    break
        if bpos is not None:
            hpos = bpos - 1
            while hpos >= pl_s and clean[hpos].isspace():
                hpos -= 1
            if hpos >= pl_s and clean[hpos] == "#":
                attrs_rev.insert(0, raw[hpos:pl_e].strip())
                cursor = pl_s
                continue
        break
    attrs_rev.reverse()
    doc_lines = list(reversed(doc_lines_rev))
    return attrs_rev, doc_lines


def doc_first_paragraph(doc_lines: list[str]) -> str:
    """取 /// 文档首段（空行分段），压平空白并截断到 200 字内。"""
    para_lines: list[str] = []
    for ln in doc_lines:
        if not ln:
            if para_lines:
                break
            continue
        para_lines.append(ln)
    text = re.sub(r"\s+", " ", " ".join(para_lines)).strip()
    if len(text) > 200:
        cut = text[:200]
        # 优先在句号/分号边界截断（后半段至少有 40 字才回退到句末，否则直接截断）
        last_stop = max(cut.rfind("。"), cut.rfind("；"))
        if last_stop >= 40:
            cut = cut[: last_stop + 1]
        text = cut.rstrip()
    return text


def parse_serde_attrs(attrs: list[str]) -> dict:
    out: dict = {}
    for a in attrs:
        a_clean = mask_noncode(a)
        for sm in re.finditer(r"serde\s*\(", a_clean):
            open_idx = a_clean.index("(", sm.start())
            close_idx = match_pair(a_clean, open_idx, "(", ")")
            if close_idx == -1:
                continue
            inner_raw = a[open_idx + 1:close_idx]
            inner_clean = a_clean[open_idx + 1:close_idx]
            for s_off, e_off in split_segments(inner_clean):
                item = inner_raw[s_off:e_off].strip()
                if not item:
                    continue
                if item.startswith("rename_all"):
                    if "=" in item:
                        v = item.split("=", 1)[1].strip()
                        if v.startswith('"') and v.endswith('"'):
                            out["rename_all"] = v[1:-1]
                    continue
                if item.startswith("rename("):
                    m = re.search(r'deserialize\s*=\s*"([^"]+)"', item)
                    if m is None:
                        m = re.search(r'"([^"]+)"', item)
                    if m:
                        out["rename"] = m.group(1)
                    continue
                if item.startswith("rename") and "=" in item:
                    v = item.split("=", 1)[1].strip()
                    if v.startswith('"') and v.endswith('"'):
                        out["rename"] = v[1:-1]
                    continue
                if item == "default" or item.startswith("default =") or item.startswith("default="):
                    out["default"] = True
                    continue
                if item == "skip" or item == "skip_deserializing":
                    out["skip"] = True
                    continue
                if item == "flatten" or item.startswith("flatten "):
                    out["flatten"] = True
                    continue
    return out


def apply_rename_all(name: str, rule: str | None) -> str:
    if not rule or rule == "none":
        return name
    if rule == "camelCase":
        parts = name.split("_")
        if len(parts) == 1:
            return parts[0][:1].lower() + parts[0][1:] if parts[0] else parts[0]
        head = parts[0][:1].lower() + parts[0][1:]
        return head + "".join(p[:1].upper() + p[1:] for p in parts[1:] if p)
    if rule == "PascalCase":
        return "".join(p[:1].upper() + p[1:] for p in name.split("_") if p)
    if rule == "snake_case":
        s1 = re.sub(r"(.)([A-Z][a-z]+)", r"\1_\2", name)
        s2 = re.sub(r"([a-z0-9])([A-Z])", r"\1_\2", s1)
        return s2.lower()
    if rule == "SCREAMING_SNAKE_CASE":
        return apply_rename_all(name, "snake_case").upper()
    if rule == "lowercase":
        return name.lower()
    if rule == "UPPERCASE":
        return name.upper()
    if rule == "kebab-case":
        return apply_rename_all(name, "snake_case").replace("_", "-")
    if rule == "SCREAMING-KEBAB-CASE":
        return apply_rename_all(name, "kebab-case").upper()
    return name


# ---------------------------------------------------------------------------
# 全源码索引：fn / struct / enum / type / use 映射 + JSON Schema 生成
# ---------------------------------------------------------------------------

def parse_param_type(p: str) -> str:
    m = re.match(r"^(?:mut\s+)?(?:ref\s+)?[A-Za-z_][A-Za-z0-9_]*\s*:\s*(.+)$", p.strip(), re.S)
    return re.sub(r"\s+", " ", m.group(1).strip()) if m else p.strip()


class RustIndex:
    def __init__(self, src_dir: Path):
        self.src_dir = src_dir
        self.raw_files: dict[str, str] = {}
        self.clean_files: dict[str, str] = {}
        self.all_rels: set[str] = set()
        self.fn_index: dict[str, list[dict]] = defaultdict(list)
        self.fn_body_spans: dict[str, list[tuple[int, int]]] = {}
        self.mod_spans: dict[str, list[tuple[str, int, int]]] = {}
        self.type_index: dict[str, list[dict]] = defaultdict(list)
        self.use_maps: dict[str, dict[str, tuple[str, str]]] = {}
        self.loose_fallbacks: Counter = Counter()

        paths = sorted(src_dir.rglob("*.rs"))
        for f in paths:
            rel = f.relative_to(src_dir).as_posix()
            raw = f.read_text(encoding="utf-8")
            clean = mask_noncode(raw)
            self.raw_files[rel] = raw
            self.clean_files[rel] = clean
            self.all_rels.add(rel)

        for rel in sorted(self.raw_files):
            self._index_functions(rel)
        for rel in sorted(self.raw_files):
            self._index_mod_spans(rel)
        for rel in sorted(self.raw_files):
            self._index_use_map(rel)
        for rel in sorted(self.raw_files):
            self._index_types(rel)

    @staticmethod
    def file_module_parts(rel: str) -> list[str]:
        b = rel[:-3] if rel.endswith(".rs") else rel
        if b.endswith("/mod"):
            b = b[:-4]
        if b in ("lib", "main"):
            return []
        return b.split("/") if b else []

    def _index_functions(self, rel: str) -> None:
        raw = self.raw_files[rel]
        clean = self.clean_files[rel]
        spans = []
        fn_re = re.compile(r"\b(pub(?:\([^)]*\))?\s+)?(?:async\s+)?(?:unsafe\s+)?(?:extern\s+(?:\"[^\"]*\"\s*)?)?fn\s+([A-Za-z0-9_]+)")
        for m in fn_re.finditer(clean):
            name = m.group(2)
            vis_raw = (m.group(1) or "").strip()
            vis_rank = 2 if vis_raw == "pub" else (1 if vis_raw else 0)
            i = m.end()
            angle = 0
            while i < len(clean):
                ch = clean[i]
                if ch == "<":
                    angle += 1
                elif ch == ">":
                    angle = max(0, angle - 1)
                elif ch == "(" and angle == 0:
                    break
                i += 1
            if i >= len(clean):
                continue
            j = match_pair(clean, i, "(", ")")
            if j < 0:
                continue
            params_s = clean[i + 1:j]
            k = j + 1
            ad = pd = bd = 0
            while k < len(clean):
                ch = clean[k]
                if ch == "<":
                    ad += 1
                elif ch == ">":
                    ad = max(0, ad - 1)
                elif ch == "(":
                    pd += 1
                elif ch == ")":
                    pd = max(0, pd - 1)
                elif ch == "[":
                    bd += 1
                elif ch == "]":
                    bd = max(0, bd - 1)
                elif ad == 0 and pd == 0 and bd == 0 and ch in "{;":
                    break
                k += 1
            if k < len(clean) and clean[k] == "{":
                end_b = match_pair(clean, k, "{", "}")
                if end_b > k:
                    spans.append((k, end_b))
            ret_s = clean[j + 1:k].strip()
            parts = split_top(params_s)
            is_method = False
            for p in parts:
                if re.match(r"^(?:&\s*(?:'\w+\s+)?(?:mut\s+)?)?self\b|^mut\s+self\b|^self\s*:", p):
                    is_method = True
                    break
            attrs, doc_lines = collect_prefix_attrs_docs(raw, clean, m.start())
            self.fn_index[name].append({
                "name": name,
                "rel": rel,
                "pos": m.start(),
                "vis_rank": vis_rank,
                "is_method": is_method,
                "parts": parts,
                "types": [parse_param_type(p) for p in parts],
                "ret_s": ret_s,
                "attrs": attrs,
                "doc_lines": doc_lines,
                "doc": doc_first_paragraph(doc_lines),
            })
        spans.sort()
        self.fn_body_spans[rel] = spans

    def in_fn_body(self, rel: str, pos: int) -> bool:
        spans = self.fn_body_spans.get(rel, ())
        if not spans:
            return False
        starts = [a for a, _ in spans]
        idx = bisect.bisect_right(starts, pos) - 1
        if idx >= 0 and spans[idx][0] < pos < spans[idx][1]:
            return True
        return False

    def _index_mod_spans(self, rel: str) -> None:
        clean = self.clean_files[rel]
        ms = []
        for m in re.finditer(r"\bmod\s+([A-Za-z_][A-Za-z0-9_]*)\s*\{", clean):
            if self.in_fn_body(rel, m.start()):
                continue
            bpos = clean.index("{", m.start())
            epos = match_pair(clean, bpos, "{", "}")
            if epos > bpos:
                ms.append((m.group(1), m.start(), epos))
        self.mod_spans[rel] = ms

    def mod_chain_of(self, rel: str, pos: int) -> tuple[str, ...]:
        chain = [(st, name) for (name, st, en) in self.mod_spans.get(rel, ()) if st < pos < en]
        chain.sort()
        return tuple(name for _, name in chain)

    def module_rel_for_path(self, mod_parts: list[str]) -> str | None:
        if not mod_parts:
            return "lib.rs" if "lib.rs" in self.all_rels else None
        cand1 = "/".join(mod_parts) + ".rs"
        cand2 = "/".join(mod_parts) + "/mod.rs"
        if cand1 in self.all_rels:
            return cand1
        if cand2 in self.all_rels:
            return cand2
        return None

    def _resolve_abs_parts(self, rel: str, parts: list[str]) -> list[str]:
        base_mod = rel[:-3]
        if base_mod.endswith("/mod"):
            base_mod = base_mod[:-4]
        base_dir = [] if base_mod in ("lib", "main") else base_mod.split("/")
        if not parts:
            return base_dir
        head = parts[0]
        if head == "crate":
            return parts[1:]
        if head == "super":
            p = list(base_dir)
            idx = 0
            while idx < len(parts) and parts[idx] == "super":
                if p:
                    p.pop()
                idx += 1
            return p + parts[idx:]
        if head == "self":
            return base_dir + parts[1:]
        return base_dir + parts

    def _index_use_map(self, rel: str) -> None:
        clean = self.clean_files[rel]
        um: dict[str, tuple[str, str]] = {}
        for m in re.finditer(r"\b(?:pub\s+)?use\s+([^;]+);", clean):
            expr = m.group(1).strip()
            entries = []
            if "{" in expr and expr.rstrip().endswith("}"):
                open_b = expr.index("{")
                close_b = expr.rindex("}")
                prefix = expr[:open_b].strip()
                if prefix.endswith("::"):
                    prefix = prefix[:-2]
                inner = expr[open_b + 1:close_b]
                for sub in split_top(inner):
                    sub = sub.strip()
                    if not sub or sub == "self" or sub == "*":
                        continue
                    entries.append((prefix + "::" + sub) if prefix else sub)
            else:
                if expr.endswith("::*"):
                    continue
                entries.append(expr)
            for e in entries:
                e = e.strip()
                local_alias = None
                am = re.search(r"\s+as\s+([A-Za-z_][A-Za-z0-9_]*)$", e)
                if am:
                    local_alias = am.group(1)
                    e = e[:am.start()].strip()
                parts = [p for p in e.split("::") if p]
                if len(parts) < 2:
                    continue
                abs_parts = self._resolve_abs_parts(rel, parts)
                if len(abs_parts) < 2:
                    continue
                parent_file = self.module_rel_for_path(abs_parts[:-1])
                if parent_file:
                    item_orig = abs_parts[-1]
                    key_name = local_alias or item_orig
                    um[key_name] = (parent_file, item_orig)
        self.use_maps[rel] = um

    def _index_types(self, rel: str) -> None:
        raw = self.raw_files[rel]
        clean = self.clean_files[rel]
        for m in re.finditer(r"\b(pub(?:\([^)]*\))?\s+)?struct\s+([A-Za-z0-9_]+)(?:\s*<([^>{}]*)>)?\s*", clean):
            if self.in_fn_body(rel, m.start()):
                continue
            name = m.group(2)
            generics = [g.strip() for g in split_top(m.group(3) or "") if g.strip() and not g.strip().startswith("'") and not g.strip().startswith("const ")]
            vis = m.group(1)
            p = m.end()
            while p < len(clean) and clean[p].isspace():
                p += 1
            attrs, doc_lines = collect_prefix_attrs_docs(raw, clean, m.start())
            serde = parse_serde_attrs(attrs)
            item = {
                "kind": "struct", "name": name, "rel": rel, "pos": m.start(),
                "mod_chain": self.mod_chain_of(rel, m.start()),
                "generics": generics, "vis_pub": bool(vis and vis.strip() == "pub"),
                "serde": serde, "doc": doc_first_paragraph(doc_lines),
            }
            if p < len(clean) and clean[p] == "{":
                close = match_pair(clean, p, "{", "}")
                if close < 0:
                    continue
                body_clean = clean[p + 1:close]
                body_raw = raw[p + 1:close]
                fields = []
                for s_off, e_off in split_segments(body_clean):
                    seg_raw = body_raw[s_off:e_off]
                    seg_cl = body_clean[s_off:e_off]
                    fa, fdocs, meta_end = strip_meta(seg_raw, seg_cl)
                    rest = seg_cl[meta_end:]
                    fm = re.match(r"\s*(?:pub(?:\([^)]*\))?\s+)?([A-Za-z_][A-Za-z0-9_]*)\s*:\s*", rest)
                    if not fm:
                        continue
                    fields.append({
                        "name": fm.group(1),
                        "type": rest[fm.end():].strip(),
                        "serde": parse_serde_attrs(fa),
                        "doc": re.sub(r"\s+", " ", " ".join(d for d in fdocs if d)).strip()[:200],
                    })
                item["style"] = "named"
                item["fields"] = fields
            elif p < len(clean) and clean[p] == "(":
                close = match_pair(clean, p, "(", ")")
                if close < 0:
                    continue
                item["style"] = "tuple"
                item["inner"] = [x.strip() for x in split_top(clean[p + 1:close])]
            else:
                item["style"] = "unit"
            self.type_index[name].append(item)

        for m in re.finditer(r"\b(pub(?:\([^)]*\))?\s+)?enum\s+([A-Za-z0-9_]+)(?:\s*<([^>{}]*)>)?\s*", clean):
            if self.in_fn_body(rel, m.start()):
                continue
            name = m.group(2)
            generics = [g.strip() for g in split_top(m.group(3) or "") if g.strip() and not g.strip().startswith("'") and not g.strip().startswith("const ")]
            p = m.end()
            while p < len(clean) and clean[p].isspace():
                p += 1
            if p >= len(clean) or clean[p] != "{":
                continue
            close = match_pair(clean, p, "{", "}")
            if close < 0:
                continue
            body_clean = clean[p + 1:close]
            body_raw = raw[p + 1:close]
            attrs, doc_lines = collect_prefix_attrs_docs(raw, clean, m.start())
            serde = parse_serde_attrs(attrs)
            variants = []
            for s_off, e_off in split_segments(body_clean):
                seg_raw = body_raw[s_off:e_off]
                seg_cl = body_clean[s_off:e_off]
                va, _vdocs, meta_end = strip_meta(seg_raw, seg_cl)
                rest = seg_cl[meta_end:].lstrip()
                vm = re.match(r"([A-Za-z_][A-Za-z0-9_]*)", rest)
                if not vm:
                    continue
                vname = vm.group(1)
                after = rest[vm.end():].lstrip()
                has_data = after.startswith("(") or after.startswith("{")
                variants.append({"name": vname, "has_data": has_data, "serde": parse_serde_attrs(va)})
            self.type_index[name].append({
                "kind": "enum", "name": name, "rel": rel, "pos": m.start(),
                "mod_chain": self.mod_chain_of(rel, m.start()),
                "generics": generics, "serde": serde, "variants": variants,
                "doc": doc_first_paragraph(doc_lines), "vis_pub": True,
            })

        for m in re.finditer(r"\btype\s+([A-Za-z0-9_]+)(?:\s*<([^>{};]*)>)?\s*=", clean):
            if self.in_fn_body(rel, m.start()):
                continue
            name = m.group(1)
            generics = [g.strip() for g in split_top(m.group(2) or "") if g.strip() and not g.strip().startswith("'") and not g.strip().startswith("const ")]
            end = clean.find(";", m.end())
            if end == -1:
                continue
            rhs = clean[m.end():end].strip()
            self.type_index[name].append({
                "kind": "alias", "name": name, "rel": rel, "pos": m.start(),
                "mod_chain": self.mod_chain_of(rel, m.start()),
                "generics": generics, "rhs": rhs,
            })

    def resolve_in_file(self, rel: str, name: str, depth: int = 0) -> dict | None:
        if depth > 5:
            return None
        for d in self.type_index.get(name, []):
            if d["rel"] == rel:
                return d
        clean = self.clean_files.get(rel, "")
        for m in re.finditer(r"\b(?:pub\s+)?use\s+([^;]+);", clean):
            expr = m.group(1).strip()
            if name not in expr:
                continue
            targets = []
            if "{" in expr and expr.rstrip().endswith("}"):
                open_b = expr.index("{")
                prefix = expr[:open_b].strip()
                if prefix.endswith("::"):
                    prefix = prefix[:-2]
                inner = expr[open_b + 1:expr.rindex("}")]
                for sub in split_top(inner):
                    sub = sub.strip()
                    if sub == name or sub.startswith(name + " ") or sub.startswith(name + "as "):
                        targets.append((prefix + "::" + sub) if prefix else sub)
            elif expr == name or expr.endswith("::" + name):
                targets.append(expr)
            for t in targets:
                am = re.search(r"\s+as\s+([A-Za-z_][A-Za-z0-9_]*)$", t)
                local = am.group(1) if am else t.split("::")[-1]
                if local != name:
                    continue
                orig_part = t[:am.start()].strip() if am else t
                parts = [p for p in orig_part.split("::") if p]
                if len(parts) < 2:
                    continue
                abs_p = self._resolve_abs_parts(rel, parts)
                tf = self.module_rel_for_path(abs_p[:-1])
                if tf:
                    got = self.resolve_in_file(tf, abs_p[-1], depth + 1)
                    if got is not None:
                        return got
        return None

    def find_type_def(self, name: str, ctx_rel: str, ctx_mod_chain: tuple[str, ...]) -> dict | None:
        cands = self.type_index.get(name, [])
        if not cands:
            return None
        if len(cands) == 1:
            return cands[0]

        same_chain = [d for d in cands if d["rel"] == ctx_rel and d["mod_chain"] == ctx_mod_chain]
        if len(same_chain) == 1:
            return same_chain[0]
        same_file = [d for d in cands if d["rel"] == ctx_rel]
        if len(same_file) == 1:
            return same_file[0]
        if len(same_file) > 1:
            anc = [d for d in same_file if len(d["mod_chain"]) <= len(ctx_mod_chain) and ctx_mod_chain[:len(d["mod_chain"])] == d["mod_chain"]]
            if len(anc) == 1:
                return anc[0]
            minlen = min(len(d["mod_chain"]) for d in same_file)
            minc = [d for d in same_file if len(d["mod_chain"]) == minlen]
            if len(minc) == 1:
                return minc[0]

        um = self.use_maps.get(ctx_rel, {})
        if name in um:
            target_rel, orig_name = um[name]
            got = self.resolve_in_file(target_rel, orig_name)
            if got is not None:
                for d in cands:
                    if d["rel"] == got["rel"] and d["pos"] == got["pos"]:
                        return d
            in_target = [d for d in cands if d["rel"] == target_rel]
            if len(in_target) == 1:
                return in_target[0]

        # 同模块目录就近匹配（如 game_tunnel/mod.rs 引用 game_tunnel/config.rs）
        b = ctx_rel[:-3]
        if b.endswith("/mod"):
            dir_path = b[:-4]
        elif "/" in b:
            dir_path = b.rsplit("/", 1)[0]
        else:
            dir_path = ""
        near = []
        for d in cands:
            db = d["rel"][:-3]
            if db.endswith("/mod"):
                ddir = db[:-4]
            elif "/" in db:
                ddir = db.rsplit("/", 1)[0]
            else:
                ddir = ""
            if dir_path and (ddir == dir_path or ddir.startswith(dir_path + "/")):
                near.append(d)
            elif not dir_path and ddir == "":
                near.append(d)
        if near:
            same_mc = [d for d in near if d["mod_chain"] == ctx_mod_chain]
            if len(same_mc) == 1:
                return same_mc[0]
            if len(near) == 1:
                return near[0]
        return None

    def schema_of_type(
        self,
        t: str,
        ctx_rel: str,
        depth: int = 0,
        visiting: frozenset = frozenset(),
        tmap: dict | None = None,
        ctx_mod_chain: tuple[str, ...] = (),
    ) -> dict:
        t = t.strip()
        t = re.sub(r"^&\s*(?:'\w+\s+)?(?:mut\s+)?", "", t).strip()
        t = re.sub(r"\s+", " ", t).strip()

        if tmap and t in tmap:
            return self.schema_of_type(tmap[t], ctx_rel, depth, visiting, tmap, ctx_mod_chain)

        # 泛型实参替换（如 Vec<T> 内 T -> String）
        if tmap and "<" in t and t.endswith(">"):
            base_g, args_s = t.split("<", 1)
            args = split_top(args_s[:-1])
            new_args = [self.substitute_type_text(a, tmap) for a in args]
            t = f"{base_g.strip()}<{', '.join(new_args)}>"

        # Option<T> / Box<T> 解包（不增加递归深度；必填与否由 req/opt 或字段属性决定）
        if t.startswith("Option<") and t.endswith(">"):
            return self.schema_of_type(t[7:-1], ctx_rel, depth, visiting, tmap, ctx_mod_chain)
        if t.startswith("Box<") and t.endswith(">"):
            return self.schema_of_type(t[4:-1], ctx_rel, depth, visiting, tmap, ctx_mod_chain)

        # 基础标量类型不做递归，不受嵌套深度限制影响，永远给精确 type
        if t in ("String", "str"):
            return {"type": "string"}
        if t == "bool":
            return {"type": "boolean"}
        if t in ("u8", "u16", "u32", "u64", "u128", "usize"):
            s: dict = {"type": "integer", "minimum": 0}
            if t == "u16":
                s["maximum"] = 65535
            return s
        if t in ("i8", "i16", "i32", "i64", "i128", "isize"):
            return {"type": "integer"}
        if t in ("f32", "f64"):
            return {"type": "number"}
        if t == "()":
            return {"type": "null"}
        if t.startswith("serde_json::Value") or t == "Value":
            self.loose_fallbacks["serde_json::Value"] += 1
            return {"description": f"Rust 类型: {t}（任意 JSON 值）"}

        # 复合/自定义类型受递归深度上限 3 约束
        if depth > 3:
            self.loose_fallbacks[f"{t}(depth>3)"] += 1
            return {"description": f"Rust 类型: {t}（JSON 序列化形式，嵌套层级较深未展开）"}

        for vec_pref in ("Vec<", "VecDeque<"):
            if t.startswith(vec_pref) and t.endswith(">"):
                inner = t[len(vec_pref):-1]
                return {"type": "array", "items": self.schema_of_type(inner, ctx_rel, depth + 1, visiting, tmap, ctx_mod_chain)}
        if (t.startswith("HashSet<") or t.startswith("BTreeSet<")) and t.endswith(">"):
            inner = t[t.index("<") + 1:-1]
            return {"type": "array", "items": self.schema_of_type(inner, ctx_rel, depth + 1, visiting, tmap, ctx_mod_chain)}
        if (t.startswith("HashMap<") or t.startswith("BTreeMap<")) and t.endswith(">"):
            return {"type": "object"}

        if t.startswith("(") and t.endswith(")"):
            parts = split_top(t[1:-1])
            return {"type": "array", "prefixItems": [self.schema_of_type(p, ctx_rel, depth + 1, visiting, tmap, ctx_mod_chain) for p in parts]}

        full_base = t.split("<", 1)[0].strip()
        base_short = full_base.split("::")[-1]
        gargs = []
        if "<" in t and t.endswith(">"):
            gargs = split_top(t[t.index("<") + 1:-1])

        d = self.find_type_def(base_short, ctx_rel, ctx_mod_chain)
        # 若按短名带模块路径前缀能找到更精确的定义（如 game_tunnel::config::Protocol），上面 find_type_def 已覆盖常见情况
        cycle_key = f"{d['rel']}::{d.get('mod_chain', ())}::{d['name']}" if d else f"{ctx_rel}::{t}"
        if cycle_key in visiting:
            self.loose_fallbacks[f"{t}(cycle)"] += 1
            return {"description": f"Rust 类型: {t}（JSON 序列化形式，递归类型引用未展开）"}
        if d is None:
            self.loose_fallbacks[t] += 1
            return {"description": f"Rust 类型: {t}（JSON 序列化形式）"}

        next_vis = visiting | {cycle_key}
        ntmap = dict(tmap or {})
        if d.get("generics"):
            for gi, gn in enumerate(d["generics"]):
                gn_name = gn.split(":")[0].strip()
                if gi < len(gargs):
                    ntmap[gn_name] = gargs[gi]

        kind = d["kind"]
        if kind == "alias":
            return self.schema_of_type(d["rhs"], d["rel"], depth + 1, next_vis, ntmap, d.get("mod_chain", ()))
        if kind == "enum":
            if d["variants"] and all(not v["has_data"] for v in d["variants"]):
                vals = []
                for v in d["variants"]:
                    vn = v["serde"].get("rename") or apply_rename_all(v["name"], d["serde"].get("rename_all"))
                    vals.append(vn)
                return {"type": "string", "enum": vals}
            vnames = ", ".join(v["name"] for v in d["variants"][:12])
            self.loose_fallbacks[f"{t}(data enum)"] += 1
            return {"description": f"Rust 类型: {t}（带数据枚举，JSON 序列化形式；变体: {vnames}）"}
        if kind == "struct":
            if d["style"] == "tuple":
                if len(d["inner"]) == 1:
                    return self.schema_of_type(d["inner"][0], d["rel"], depth + 1, next_vis, ntmap, d.get("mod_chain", ()))
                return {"type": "array", "prefixItems": [self.schema_of_type(x, d["rel"], depth + 1, next_vis, ntmap, d.get("mod_chain", ())) for x in d["inner"]]}
            if d["style"] == "unit":
                return {"type": "object", "properties": {}}

            props: dict = {}
            req: list[str] = []
            struct_default = bool(d["serde"].get("default"))
            rename_all = d["serde"].get("rename_all")
            for f in d["fields"]:
                fs = f["serde"]
                if fs.get("skip"):
                    continue
                fname = fs.get("rename") or apply_rename_all(f["name"], rename_all)
                if fs.get("flatten"):
                    fsub = self.schema_of_type(f["type"], d["rel"], depth + 1, next_vis, ntmap, d.get("mod_chain", ()))
                    if fsub.get("type") == "object" and isinstance(fsub.get("properties"), dict):
                        for k, v in fsub["properties"].items():
                            if k not in props:
                                props[k] = v
                        for rk in fsub.get("required", []):
                            if rk not in req and rk in props:
                                req.append(rk)
                    continue
                fschema = self.schema_of_type(f["type"], d["rel"], depth + 1, next_vis, ntmap, d.get("mod_chain", ()))
                if f["doc"]:
                    fschema = dict(fschema)
                    desc = f["doc"]
                    if "description" in fschema:
                        desc = desc + " " + fschema["description"]
                    fschema["description"] = desc
                props[fname] = fschema
                ft = f["type"].strip()
                is_opt = ft.startswith("Option<") or bool(re.match(r"^&\s*(?:'\w+\s+)?Option<", ft))
                has_def = struct_default or fs.get("default", False)
                if not is_opt and not has_def and fname not in req:
                    req.append(fname)
            s = {"type": "object", "properties": props}
            if req:
                s["required"] = req
            return s
        self.loose_fallbacks[t] += 1
        return {"description": f"Rust 类型: {t}（JSON 序列化形式）"}

    @staticmethod
    def substitute_type_text(text: str, tmap: dict) -> str:
        out = text.strip()
        for k, v in tmap.items():
            out = re.sub(rf"\b{re.escape(k)}\b", v, out)
        return out

    def resolve_command_fn(self, canonical: str, callee: str, call_args: list[str], var_bind: dict) -> tuple[dict, str]:
        mod_path, fn_name = callee.rsplit("::", 1) if "::" in callee else ("", callee)
        n_reqopt = sum(1 for a in call_args if var_bind[a][0] in ("req", "opt"))
        scored = []
        for it in self.fn_index.get(fn_name, []):
            if it["is_method"]:
                continue
            types = it["types"]
            n_other = sum(1 for t in types if not (re.search(r"\bAppContext\b", t) or re.search(r"\bHostWindow\b", t)))
            pos_ok = False
            if len(types) == len(call_args):
                pos_ok = True
                for t, a in zip(types, call_args):
                    kind = var_bind[a][0]
                    is_ctx = bool(re.search(r"\bAppContext\b", t))
                    is_win = bool(re.search(r"\bHostWindow\b", t))
                    if kind == "ctx" and not is_ctx:
                        pos_ok = False
                    elif kind == "win" and not is_win:
                        pos_ok = False
                    elif kind in ("req", "opt") and (is_ctx or is_win):
                        pos_ok = False
            rel = it["rel"]
            rs = rel[:-3]
            fmod = rs[:-4] if rs.endswith("/mod") else rs
            if fmod in ("lib", "main"):
                fmod = ""
            mod_score = 0
            if mod_path == "":
                mod_score = 100 if fmod == "" and rel.endswith("lib.rs") else 0
            elif fmod == mod_path.replace("::", "/"):
                mod_score = 120
            else:
                fms = fmod.split("/") if fmod else []
                mps = mod_path.split("::")
                if fms and fms == mps[:len(fms)]:
                    mod_score = 60
            aj = " ".join(it["attrs"])
            if re.search(r'cfg\s*\(\s*not\s*\(\s*(?:target_os\s*=\s*"windows"|windows)\s*\)\s*\)', aj):
                cfg_score = -50
            elif re.search(r'cfg\s*\(\s*(?:target_os\s*=\s*"windows"|windows)\s*\)', aj):
                cfg_score = 5
            else:
                cfg_score = 0
            score = mod_score + it["vis_rank"] * 3 + cfg_score + (40 if pos_ok else 0) + (10 if len(types) == len(call_args) else 0) + (10 if n_other == n_reqopt else 0)
            scored.append((score, it, pos_ok))
        assert scored, f"未找到命令函数定义: {canonical} callee={callee}"
        scored.sort(key=lambda x: (-x[0], x[1]["rel"], x[1]["pos"]))
        top_score, best, pos_ok = scored[0]
        assert pos_ok, f"{canonical}: 选中函数 {best['rel']} 参数位置与 bridge 绑定类型不一致"
        if len(scored) > 1:
            assert scored[1][0] != top_score, f"{canonical}: 函数消歧存在同分候选 {[ (s[1]['rel'], s[0]) for s in scored[:3] ]}"
        assert len(best["parts"]) == len(call_args), f"{canonical}: Rust 形参 {len(best['parts'])} 与实参 {len(call_args)} 不等"
        doc = doc_first_paragraph(best["doc_lines"])
        return best, doc


# ---------------------------------------------------------------------------
# cmd_bridge.rs 解析（supported_commands + match cmd 702 臂）
# ---------------------------------------------------------------------------

def parse_cmd_bridge(cb_raw: str) -> tuple[list[str], dict[str, tuple[str, str]]]:
    cb_clean = mask_noncode(cb_raw)
    m_sc = re.search(r"\bpub\s+fn\s+supported_commands\s*\(", cb_clean)
    assert m_sc, "cmd_bridge.rs 未找到 supported_commands()"
    vec_kw = cb_clean.index("vec!", m_sc.start())
    vec_open = cb_clean.index("[", vec_kw)
    vec_close = match_pair(cb_clean, vec_open, "[", "]")
    assert vec_close > vec_open
    supported = re.findall(r'"([^"]+)"', cb_raw[vec_open + 1:vec_close])
    assert len(supported) == len(set(supported)), "supported_commands() 内存在重复 canonical"
    assert len(supported) == 700, f"supported_commands() 预期 700 项，实际 {len(supported)}"
    supported_set = set(supported)

    start_match = cb_clean.index("match cmd {")
    end_match = m_sc.start()
    region_raw = cb_raw[start_match:end_match]
    head_re = re.compile(r'(?m)^\s*((?:"[^"]+")(?:\s*\|\s*"[^"]+")*)\s*=>\s*')
    heads = list(head_re.finditer(region_raw))
    assert len(heads) == 702, f"match cmd 预期 702 个分支头，实际 {len(heads)}"

    arms: dict[str, tuple[str, str]] = {}
    noncanon_bares: set[str] = set()
    for idx, h in enumerate(heads):
        s_abs = start_match + h.start()
        hend_abs = start_match + h.end()
        body_end_abs = start_match + heads[idx + 1].start() if idx + 1 < len(heads) else end_match
        htext = cb_raw[s_abs:hend_abs]
        strs = re.findall(r'"([^"]+)"', htext)
        hits: set[str] = set()
        for st in strs:
            s2 = st[len("crate::"):] if st.startswith("crate::") else st
            if s2 in supported_set:
                hits.add(s2)
        if len(hits) == 1:
            c = next(iter(hits))
            assert c not in arms, f"canonical 命中多个 match arm: {c}"
            arms[c] = (cb_raw[hend_abs:body_end_abs], cb_clean[hend_abs:body_end_abs])
        else:
            assert len(hits) == 0, f"分支头异常匹配多个 canonical: {htext!r}"
            noncanon_bares.add(strs[0])

    assert set(arms.keys()) == supported_set, f"arm 覆盖与 supported_commands 非双射: 缺 {sorted(supported_set - set(arms.keys()))[:5]}"
    assert noncanon_bares == set(NON_CANONICAL_ARM_BARES), f"非导出分支头不符预期: {noncanon_bares}"
    return supported, arms


def parse_arm_bindings(braw: str, bclean: str) -> tuple[str, list[str], dict[str, tuple[str, str | None, str | None]]]:
    m = re.search(r"crate::([A-Za-z0-9_:]+)\s*\(", bclean)
    assert m, "arm 内未找到 crate:: 调用"
    callee = m.group(1)
    all_crates = re.findall(r"crate::([A-Za-z0-9_:]+)\s*\(", bclean)
    assert len(all_crates) == 1, f"arm 内出现多个 crate:: 调用，需人工核对: {all_crates}"

    open_paren = m.end() - 1
    close_paren = match_pair(bclean, open_paren, "(", ")")
    assert close_paren > open_paren
    call_args = split_top(bclean[open_paren + 1:close_paren])
    for a in call_args:
        assert re.fullmatch(r"v_arg_\d+", a), f"arm 实参不是简单 v_arg_N 变量: {a!r}"

    var_bind: dict[str, tuple[str, str | None, str | None]] = {}
    for bm in re.finditer(r"\blet\s+(v_arg_\d+)\s*=\s*", bclean):
        vname = bm.group(1)
        semi = bclean.find(";", bm.end())
        stmt_end = semi if semi != -1 else min(len(braw), bm.end() + 300)
        tail_raw = braw[bm.end():stmt_end]
        mr = re.match(r'(req|opt)\s*\(\s*&\s*args\s*,\s*"([^"]+)"\s*,\s*"([^"]+)"', tail_raw)
        if mr:
            var_bind[vname] = (mr.group(1), mr.group(2), mr.group(3))
            continue
        mr = re.match(r"(ctx_owned|win_owned)\b", tail_raw)
        if mr:
            kind = "ctx" if mr.group(1) == "ctx_owned" else "win"
            var_bind[vname] = (kind, None, None)
            continue
        var_bind[vname] = ("other", None, None)

    for a in call_args:
        assert a in var_bind and var_bind[a][0] != "other", f"实参 {a} 未匹配到 req/opt/ctx/win 绑定"
    return callee, call_args, var_bind


# ---------------------------------------------------------------------------
# 描述拼装
# ---------------------------------------------------------------------------

def build_description(canonical: str, bare: str, group: str, doc: str, group_label_zh: dict[str, str]) -> tuple[str, str]:
    if canonical in CURATED_DESC_ZH:
        desc = CURATED_DESC_ZH[canonical]
        return re.sub(r"\s+", " ", desc).strip()[:300], "curated"
    tdesc = domain_desc(canonical, bare, group)
    if tdesc:
        return re.sub(r"\s+", " ", tdesc).strip()[:300], "template"
    if doc:
        return doc, "doc"
    glabel = group_label_zh.get(group, group)
    return f"{glabel}：{bare}", "fallback"


# ---------------------------------------------------------------------------
# catalog.rs 与 curated.rs 只读静态交叉解析
# ---------------------------------------------------------------------------

def _static_bracket_span(clean: str, static_name: str) -> tuple[int, int]:
    m = re.search(rf"\bpub\s+static\s+{re.escape(static_name)}\b", clean)
    if not m:
        raise ValueError(f"未找到 `pub static {static_name}`")
    eq = clean.index("=", m.end())
    bopen = clean.index("[", eq)
    bclose = match_pair(clean, bopen, "[", "]")
    if bclose < 0:
        raise ValueError(f"`{static_name}` 数组括号未闭合")
    return bopen + 1, bclose


def parse_catalog_rs(catalog_raw: str) -> dict:
    clean = mask_noncode(catalog_raw)
    # GROUPS: 16 个 GroupDef
    g0, g1 = _static_bracket_span(clean, "GROUPS")
    groups: list[tuple[str, str]] = []
    for m in re.finditer(r"\bGroupDef\s*\{", clean[g0:g1]):
        bpos = g0 + m.end() - 1
        epos = match_pair(clean, bpos, "{", "}")
        blk = catalog_raw[bpos + 1:epos]
        mid = re.search(r'\bid\s*:\s*"([^"]+)"', blk)
        ml = re.search(r'\blabel\s*:\s*"([^"]+)"', blk)
        assert mid and ml, "GroupDef 缺少 id 或 label"
        groups.append((mid.group(1), ml.group(1)))
    assert len(groups) == 16 and len({g[0] for g in groups}) == 16, f"GROUPS 解析异常: {len(groups)}"
    assert {g[0] for g in groups} == GROUP_IDS, "catalog.rs GROUPS 的 16 个 id 与生成器分组定义不一致"

    # AGGREGATE_TOOLS: 16 个 AggregateDef
    a0, a1 = _static_bracket_span(clean, "AGGREGATE_TOOLS")
    aggs: list[dict] = []
    for m in re.finditer(r"\bAggregateDef\s*\{", clean[a0:a1]):
        bpos = a0 + m.end() - 1
        epos = match_pair(clean, bpos, "{", "}")
        blk_raw = catalog_raw[bpos + 1:epos]
        blk_clean = clean[bpos + 1:epos]
        mtn = re.search(r'\btool_name\s*:\s*"([^"]+)"', blk_raw)
        mg = re.search(r'\bgroup\s*:\s*"([^"]+)"', blk_raw)
        mt = re.search(r"\btop\s*:\s*&\s*\[", blk_clean)
        assert mtn and mg and mt, "AggregateDef 字段缺失"
        topen_abs = (bpos + 1) + mt.end() - 1  # mt 基于 blk_clean 偏移，换算回 clean 绝对坐标 '['
        tclose_abs = match_pair(clean, topen_abs, "[", "]")
        assert tclose_abs > topen_abs
        top = re.findall(r'"([^"]+)"', catalog_raw[topen_abs + 1:tclose_abs])
        aggs.append({"tool_name": mtn.group(1), "group": mg.group(1), "top": top})
    assert len(aggs) == 16, f"AGGREGATE_TOOLS 应有 16 项，实际 {len(aggs)}"
    assert len({a["tool_name"] for a in aggs}) == 16, "AGGREGATE_TOOLS tool_name 有重复"
    assert len({a["group"] for a in aggs}) == 16, "AGGREGATE_TOOLS group 有重复或不全"

    # CURATED_BACKEND_SPEC: 112 个 (tool_name, canonical)
    c0, c1 = _static_bracket_span(clean, "CURATED_BACKEND_SPEC")
    pairs = re.findall(r'\(\s*"([^"]+)"\s*,\s*"([^"]+)"\s*\)', catalog_raw[c0:c1])
    assert len(pairs) == 112, f"CURATED_BACKEND_SPEC 应有 112 项，实际 {len(pairs)}"
    return {"groups": groups, "aggregates": aggs, "curated_backend_spec": pairs}


def check_catalog_rs_contracts(cat_info: dict, supported_set: set[str], bare_group: dict[str, str]) -> list[str]:
    errors: list[str] = []
    aggs = cat_info["aggregates"]
    agg_names = [a["tool_name"] for a in aggs]
    if len(aggs) != 16 or len(set(agg_names)) != 16:
        errors.append(f"AGGREGATE_TOOLS 数量或唯一性异常: {len(aggs)}")
    for a in aggs:
        tn, g, top = a["tool_name"], a["group"], a["top"]
        if not NAME_RE.match(tn):
            errors.append(f"聚合工具名不符合命名正则: {tn}")
        if g not in GROUP_IDS:
            errors.append(f"聚合工具 {tn} 的 group={g} 不在 16 组内")
        if not (1 <= len(top) <= 8):
            errors.append(f"聚合工具 {tn} 的 top 数量 {len(top)} 不在 1..=8")
        for b in top:
            if bare_group.get(b) != g:
                errors.append(f"聚合工具 {tn} (group={g}) 的 top 示例 bare={b} 不属于本组 canonical（实际组 {bare_group.get(b)}）")

    spec = cat_info["curated_backend_spec"]
    tool_names = [p[0] for p in spec]
    if len(spec) != 112:
        errors.append(f"CURATED_BACKEND_SPEC 应为 112 项，实际 {len(spec)}")
    if len(set(tool_names)) != len(tool_names):
        errors.append("CURATED_BACKEND_SPEC 的 tool_name 存在重复")
    bad_canon = [c for _, c in spec if c not in supported_set]
    if bad_canon:
        errors.append(f"CURATED_BACKEND_SPEC 含不在 700 supported_commands 内的 canonical: {bad_canon[:10]}")
    return errors


def check_five_name_sets(
    raw_names: set[str],
    agg_names: set[str],
    hl_names: set[str],
    curated_backend_names: set[str],
    meta_names: set[str],
    strict_sizes: bool = True,
) -> list[str]:
    errors: list[str] = []
    named = [
        ("700 raw 工具名", raw_names, 700),
        ("16 聚合工具名", agg_names, 16),
        ("33 高层工具名", hl_names, 33),
        ("112 CURATED_BACKEND_SPEC friendly 名", curated_backend_names, 112),
        ("2 元工具名", meta_names, 2),
    ]
    if strict_sizes:
        for label, s, expect in named:
            if len(s) != expect:
                errors.append(f"{label} 集合大小应为 {expect}，实际 {len(s)}")
    for label, s in (("raw", raw_names), ("aggregate", agg_names)):
        bad = [n for n in s if not NAME_RE.match(n)]
        if bad:
            errors.append(f"{label} 名字不满足 ^[a-zA-Z0-9_-]{{1,64}}$: {bad[:10]}")
    for i in range(len(named)):
        for j in range(i + 1, len(named)):
            li, si, _ = named[i]
            lj, sj, _ = named[j]
            inter = si & sj
            if inter:
                errors.append(f"名字集合两两相交非空：{li} ∩ {lj} 冲突 {len(inter)} 个: {sorted(inter)[:10]}")
    return errors


def parse_and_check_curated_rs(curated_raw: str, script_destructive_set: set[str]) -> tuple[list[str], list[str]]:
    """返回 (解析到的 HIGH_LEVEL_SPECS 名字列表, 错误信息列表)。不抛未包装异常，供 --check 一次汇总所有问题。"""
    errors: list[str] = []
    clean = mask_noncode(curated_raw)
    hl_names: list[str] = []

    # 1. HIGH_LEVEL_SPECS
    items_parsed = 0
    try:
        h0, h1 = _static_bracket_span(clean, "HIGH_LEVEL_SPECS")
        inner_clean = clean[h0:h1]
        inner_raw = curated_raw[h0:h1]
        segs = split_segments(inner_clean)
        names_seen: list[str] = []
        groups_seen: list[str] = []
        tiers_seen: list[str] = []
        for idx, (s_off, e_off) in enumerate(segs):
            blk = inner_raw[s_off:e_off]
            blk_clean = inner_clean[s_off:e_off]
            mname = re.search(r'\bname\s*:\s*"([^"]+)"', blk)
            mgroup = re.search(r'\bgroup\s*:\s*"([^"]+)"', blk)
            mtier = re.search(r"\btier\s*:\s*(?:[A-Za-z_][A-Za-z0-9_]*::)*(\w+)", blk_clean)
            mpk = re.search(r'\bpolicy_key\s*:\s*"([^"]+)"', blk)
            mschema = re.search(r'schema_json\s*:\s*r(#+)"(.*?)"\1', blk, re.S)
            schema_text = None
            if mschema:
                schema_text = mschema.group(2)
            else:
                mp = re.search(r'schema_json\s*:\s*"((?:\\.|[^"\\])*)"', blk, re.S)
                if mp:
                    raw_body = mp.group(1)
                    # 简单解包常见 Rust 普通字符串转义
                    schema_text = raw_body.replace(r'\"', '"').replace(r"\\", "\\")

            label = mname.group(1) if mname else f"#{idx}"
            if not mname:
                errors.append(f"curated.rs HIGH_LEVEL_SPECS[{idx}] 缺少 name 字段")
            else:
                names_seen.append(mname.group(1))
            if not mgroup:
                errors.append(f"curated.rs HIGH_LEVEL_SPECS {label} 缺少 group")
            else:
                groups_seen.append(mgroup.group(1))
            if not mtier:
                errors.append(f"curated.rs HIGH_LEVEL_SPECS {label} 缺少 tier")
            else:
                tiers_seen.append(mtier.group(1))
            if not mpk or not mpk.group(1):
                errors.append(f"curated.rs HIGH_LEVEL_SPECS {label} 缺少非空 policy_key")
            if schema_text is None:
                errors.append(f"curated.rs HIGH_LEVEL_SPECS {label} 的 schema_json 未能以 r##\"...\"## 提取")
            else:
                try:
                    sval = json.loads(schema_text)
                    if not isinstance(sval, dict) or sval.get("type") != "object":
                        errors.append(f"curated.rs {label} schema_json 顶层不是 type==\"object\" 的对象")
                    else:
                        props = sval.get("properties", {})
                        if not isinstance(props, dict):
                            errors.append(f"curated.rs {label} schema_json 的 properties 不是 object")
                        elif "required" in sval:
                            req = sval["required"]
                            if not isinstance(req, list) or not set(req).issubset(set(props.keys())):
                                errors.append(f"curated.rs {label} schema_json 的 required 不是 properties 键的子集: {req}")
                except Exception as e:  # json.JSONDecodeError
                    errors.append(f"curated.rs {label} schema_json JSON 解析失败: {e}")

        items_parsed = len(segs)
        hl_names = names_seen
        if items_parsed != 33:
            hint = "（当前含 TEMPORARY CONTRACT STUB，curated.rs 正由并行 agent 编写）" if "TEMPORARY CONTRACT STUB" in curated_raw else ""
            errors.append(f"curated.rs HIGH_LEVEL_SPECS 应有 33 项，实际解析到 {items_parsed} 项{hint}")
        if len(names_seen) != len(set(names_seen)):
            dup = [n for n, cnt in Counter(names_seen).items() if cnt > 1]
            errors.append(f"curated.rs HIGH_LEVEL_SPECS name 存在重复: {dup}")
        missing_hl = sorted(EXPECTED_HIGH_LEVEL_NAMES - set(names_seen))
        extra_hl = sorted(set(names_seen) - EXPECTED_HIGH_LEVEL_NAMES)
        if missing_hl or extra_hl:
            errors.append(f"curated.rs HIGH_LEVEL_SPECS 33 名字集合与预期不符: missing={missing_hl}, extra={extra_hl}")
        bad_groups = [g for g in groups_seen if g not in GROUP_IDS]
        if bad_groups:
            errors.append(f"curated.rs HIGH_LEVEL_SPECS 存在非法 group: {bad_groups[:10]}")
        bad_tiers = [t for t in tiers_seen if t not in TIERS]
        if bad_tiers:
            errors.append(f"curated.rs HIGH_LEVEL_SPECS 存在非法 tier: {bad_tiers[:10]}")
    except Exception as e:
        hint = "（检测到 TEMPORARY CONTRACT STUB）" if "TEMPORARY CONTRACT STUB" in curated_raw else ""
        errors.append(f"curated.rs HIGH_LEVEL_SPECS 解析异常{hint}: {e}")

    # 2. DESTRUCTIVE_IMPACT
    try:
        d0, d1 = _static_bracket_span(clean, "DESTRUCTIVE_IMPACT")
        dblk = curated_raw[d0:d1]
        keys_list = re.findall(r'\(\s*"([^"]+)"\s*,', dblk)
        keys_set = set(keys_list)
        if len(keys_list) != len(keys_set):
            dup = sorted(k for k, cnt in Counter(keys_list).items() if cnt > 1)
            errors.append(f"curated.rs DESTRUCTIVE_IMPACT 存在重复 canonical 键: {dup}")
        only_in_script = sorted(script_destructive_set - keys_set)
        only_in_curated = sorted(keys_set - script_destructive_set)
        if only_in_script or only_in_curated:
            hint = "（当前含 TEMPORARY CONTRACT STUB，curated.rs 未完工）" if "TEMPORARY CONTRACT STUB" in curated_raw and not keys_set else ""
            errors.append(
                f"Destructive 集合与 curated.rs DESTRUCTIVE_IMPACT 键集合不相等{hint} "
                f"(script={len(script_destructive_set)}, curated={len(keys_set)}): "
                f"only_in_script={only_in_script}, only_in_curated={only_in_curated}"
            )
    except Exception as e:
        errors.append(f"curated.rs DESTRUCTIVE_IMPACT 解析异常: {e}")

    return hl_names, errors


# ---------------------------------------------------------------------------
# 目录生成与硬断言
# ---------------------------------------------------------------------------

def build_catalog() -> dict:
    _self_test_internals()

    cb_raw = CMD_BRIDGE_PATH.read_text(encoding="utf-8")
    supported, arms = parse_cmd_bridge(cb_raw)
    supported_set = set(supported)

    rust_index = RustIndex(SRC)

    cat_raw = CATALOG_RS_PATH.read_text(encoding="utf-8")
    cat_info = parse_catalog_rs(cat_raw)
    group_label_zh = dict(cat_info["groups"])

    # 组计数与互斥
    group_counts = Counter(group_for(c) for c in supported)
    assert set(group_counts.keys()) == GROUP_IDS, f"分组集合与 16 组不符: {set(group_counts.keys()) ^ GROUP_IDS}"
    assert sum(group_counts.values()) == 700
    assert dict(group_counts) == EXPECTED_GROUP_COUNTS, (
        f"组计数与预期不符: 实际 {dict(group_counts)}，预期 {EXPECTED_GROUP_COUNTS}"
    )

    bares = [c.rsplit("::", 1)[-1] for c in supported]
    assert len(set(bares)) == 700, "700 个 bare 名存在重复（aggregate action.enum 依赖 bare 唯一）"
    bare_group = {c.rsplit("::", 1)[-1]: group_for(c) for c in supported}

    cat_rs_errors = check_catalog_rs_contracts(cat_info, supported_set, bare_group)
    assert not cat_rs_errors, "catalog.rs 契约硬断言失败:\n" + "\n".join(cat_rs_errors)

    # EXACT_TIER / 覆盖表键合法性
    assert set(EXACT_TIER.keys()).issubset(supported_set), f"EXACT_TIER 含未知 canonical: {sorted(set(EXACT_TIER) - supported_set)[:10]}"
    assert set(LIGHT_CONTROL_CANONICALS).issubset(supported_set)
    assert set(READONLY_EXTRA).issubset(supported_set)
    assert set(CURATED_DESC_ZH.keys()).issubset(supported_set), (
        f"CURATED_DESC_ZH 含未知 canonical: {sorted(set(CURATED_DESC_ZH.keys()) - supported_set)}"
    )
    assert set(PROGRESS_EVENTS_MAP.keys()).issubset(supported_set)
    assert set(MUSIC_API_SYSTEM_WRITE).issubset(supported_set)
    for c in MUSIC_API_SYSTEM_WRITE:
        assert c.startswith("music_api::") and c not in LIGHT_CONTROL_CANONICALS

    derived_destructive: set[str] = set()
    needs_window_set: set[str] = set()
    desc_source_counts: Counter = Counter()
    nodoc_total = 0
    nodoc_source_counts: Counter = Counter()
    tier_matrix: dict[str, Counter] = {g: Counter() for g in EXPECTED_GROUP_COUNTS}

    entries: list[dict] = []
    for c in sorted(supported_set):
        braw, bclean = arms[c]
        callee, call_args, var_bind = parse_arm_bindings(braw, bclean)
        fn_info, doc = rust_index.resolve_command_fn(c, callee, call_args, var_bind)
        types = fn_info["types"]

        properties: dict = {}
        required: list[str] = []
        non_ctx_count = 0
        used_kinds = []
        for pos_idx, (t, a) in enumerate(zip(types, call_args)):
            kind, k1, k2 = var_bind[a]
            used_kinds.append(kind)
            is_ctx_t = bool(re.search(r"\bAppContext\b", t))
            is_win_t = bool(re.search(r"\bHostWindow\b", t))
            if kind == "ctx":
                assert is_ctx_t, f"{c}: 第 {pos_idx} 参 bridge 传 ctx 但 Rust 类型为 {t}"
                continue
            if kind == "win":
                assert is_win_t, f"{c}: 第 {pos_idx} 参 bridge 传 win 但 Rust 类型为 {t}"
                continue
            assert kind in ("req", "opt"), f"{c}: 未知绑定类型 {kind}"
            assert not is_ctx_t and not is_win_t, f"{c}: 非 ctx/win 绑定对应到 ctx/win 形参 {t}"
            non_ctx_count += 1
            assert isinstance(k1, str) and k1, f"{c}: 参数缺少 k1"

            pschema = rust_index.schema_of_type(t, fn_info["rel"], 0, frozenset(), None, rust_index.mod_chain_of(fn_info["rel"], fn_info["pos"]))
            pschema = dict(pschema)
            if k2 and k2 != k1:
                if "description" in pschema:
                    pschema["description"] = f"{pschema['description']}（也兼容参数名 {k2}）"
                else:
                    pschema["description"] = f"{k1} 参数（也兼容参数名 {k2}）"
            assert k1 not in properties, f"{c}: 参数 key {k1} 重复"
            properties[k1] = pschema
            if kind == "req":
                required.append(k1)

        assert non_ctx_count == len(call_args) - used_kinds.count("ctx") - used_kinds.count("win")
        needs_window = "win" in used_kinds
        if needs_window:
            needs_window_set.add(c)

        input_schema: dict = {"type": "object", "properties": properties}
        if required:
            input_schema["required"] = required
        schema_json = json.dumps(input_schema, ensure_ascii=False, separators=(",", ":"), sort_keys=True)

        # 每个 inputSchema 自身硬校验
        parsed_back = json.loads(schema_json)
        assert isinstance(parsed_back, dict) and parsed_back.get("type") == "object"
        assert isinstance(parsed_back.get("properties"), dict)
        assert "additionalProperties" not in parsed_back
        if "required" in parsed_back:
            assert isinstance(parsed_back["required"], list) and parsed_back["required"]
            assert set(parsed_back["required"]).issubset(set(parsed_back["properties"].keys()))

        group = group_for(c)
        tier = classify_tier(c)
        assert tier in TIERS and tier != "UNCLASSIFIED", f"{c} 分级非法: {tier}"
        bare = c.rsplit("::", 1)[-1]
        if is_destructive(c, bare):
            derived_destructive.add(c)
        assert (tier == "Destructive") == (c in derived_destructive)

        desc, dsource = build_description(c, bare, group, doc, group_label_zh)
        assert desc and "\n" not in desc and "\r" not in desc
        desc_source_counts[dsource] += 1
        if not doc:
            nodoc_total += 1
            nodoc_source_counts[dsource] += 1

        progress_events = list(PROGRESS_EVENTS_MAP.get(c, []))
        assert all(isinstance(ev, str) and ev for ev in progress_events)

        tier_matrix[group][tier] += 1
        entries.append({
            "canonical": c,
            "bare": bare,
            "group": group,
            "tier": tier,
            "desc": desc,
            "schema_json": schema_json,
            "needs_window": needs_window,
            "progress_events": progress_events,
        })

    # ---- 目录级硬断言 ----
    assert needs_window_set == EXPECTED_NEEDS_WINDOW, (
        f"needs_window 集合与已知 11 项不符: diff={needs_window_set ^ EXPECTED_NEEDS_WINDOW}"
    )
    assert sum(1 for e in entries if e["needs_window"]) == 11
    assert tier_matrix and sum(sum(tc.values()) for tc in tier_matrix.values()) == 700

    # 分级关键要求逐项断言
    # music_api 写信号扫描交叉断言：显式表之外不得漏掉任何 logout/cookie/qr_check/like/订阅/评论等写入
    music_api_write_signal = set()
    for c in supported_set:
        if not c.startswith("music_api::"):
            continue
        b = c.rsplit("::", 1)[-1]
        if (
            "login_cookie" in b or "logout" in b or "qr_check" in b
            or b.endswith(("_password_login", "_phone_login", "_send_captcha", "_claim_vip", "_submit_verify"))
            or b == "kugou_concept_sign" or b == "music_like" or b.endswith("_like_toggle")
            or "playlist_subscribe" in b or "send_comment" in b or b in ("music_switch_provider", "qishui_deps_download")
        ):
            music_api_write_signal.add(c)
    assert music_api_write_signal == MUSIC_API_SYSTEM_WRITE, (
        f"music_api 写命令信号扫描与显式表不一致: diff={music_api_write_signal ^ MUSIC_API_SYSTEM_WRITE}"
    )

    for c in (
        "music_api::music_login_qr_check",
        "music_api::qishui::qishui_qr_check",
        "music_api::kugou_concept::kugou_concept_qr_check",
        "df_stats::df_stats_qr_poll",
        "df_stats::df_stats_qr_wx_poll",
        "df_stats::df_stats_finish_login",
        "music_api::music_login_cookie",
        "music_api::music_like",
        "music_api::music_playlist_subscribe",
        "music_api::music_send_comment",
        "music_api::music_logout",
        "app_manager::open_app",
        "downloader::open_installer",
        "optimization::batch_apply_registry_tweaks",
        "power_settings::unhide_power_advanced_settings",
    ):
        got_t = classify_tier(c)
        assert got_t == "SystemWrite", f"{c} 必须为 SystemWrite，实际 {got_t}"
    for c in (
        "music_api::music_login_qr_key",
        "music_api::music_login_qr_create",
        "music_api::qishui::qishui_qr_get",
        "music_api::kugou_concept::kugou_concept_qr_get",
        "music_api::music_login_status",
        "music_api::music_likelist",
        "steam::format_file_size",
        "performance::get_performance_snapshot",
        "bsod_log::bsod_collect_evidence",
        "optimization::get_memory_status",
    ):
        assert classify_tier(c) == "ReadOnly", f"{c} 必须为 ReadOnly，实际 {classify_tier(c)}"
    for c in LIGHT_CONTROL_CANONICALS:
        assert classify_tier(c) == "LightControl", f"{c} 在 LIGHT_CONTROL 白名单中但分级为 {classify_tier(c)}"
    for c in derived_destructive:
        assert classify_tier(c) == "Destructive"
    assert not (derived_destructive & set(LIGHT_CONTROL_CANONICALS))
    assert not (derived_destructive & set(READONLY_EXTRA))

    # 五套名字全局零冲突（生成阶段用 33 预期高层名常量）
    raw_names = {e["canonical"].replace("::", "_") for e in entries}
    assert len(raw_names) == 700
    assert max(len(n) for n in raw_names) <= 64
    agg_names = {a["tool_name"] for a in cat_info["aggregates"]}
    curated_names = {t for t, _ in cat_info["curated_backend_spec"]}
    five_errors = check_five_name_sets(raw_names, agg_names, set(EXPECTED_HIGH_LEVEL_NAMES), curated_names, set(META_TOOL_NAMES))
    assert not five_errors, "五套名字集合存在冲突:\n" + "\n".join(five_errors)

    # 渲染 Rust 文本
    lines = [
        "// @generated by scripts/gen_mcp_catalog.py — DO NOT EDIT BY HAND",
        "use super::catalog::{GeneratedCommand, SafetyTier};",
        "",
        "pub static RAW_COMMANDS: &[GeneratedCommand] = &[",
    ]
    for e in entries:
        ev_slice = "&[]" if not e["progress_events"] else "&[" + ", ".join(rust_str(ev) for ev in e["progress_events"]) + "]"
        line = (
            "    GeneratedCommand { "
            f"canonical: {rust_str(e['canonical'])}, "
            f"bare: {rust_str(e['bare'])}, "
            f"group: {rust_str(e['group'])}, "
            f"tier: SafetyTier::{e['tier']}, "
            f"desc: {rust_str(e['desc'])}, "
            f"schema_json: {rust_str(e['schema_json'])}, "
            f"needs_window: {'true' if e['needs_window'] else 'false'}, "
            f"progress_events: {ev_slice} "
            "},"
        )
        assert "\n" not in line and "\r" not in line
        assert "\\u" not in line or re.search(r"\\u\{[0-9a-f]+\}", line) is not None
        # 严禁出现 \uXXXX 四位无花括号转义
        assert re.search(r"\\u(?!\{)[0-9a-fA-F]{4}", line) is None, f"出现非花括号 \\uXXXX 转义: {e['canonical']}"
        lines.append(line)
    lines.append("];")
    rust_text = "\n".join(lines) + "\n"

    # 校验生成条目解析回来（简单字段抽查 + 条目数）
    assert rust_text.count("    GeneratedCommand { ") == 700
    canon_in_text = re.findall(r'GeneratedCommand \{ canonical: "([^"]+)"', rust_text)
    assert canon_in_text == sorted(supported_set), "catalog_generated.rs 未按 canonical 字典序排列"

    return {
        "entries": entries,
        "rust_text": rust_text,
        "supported_set": supported_set,
        "group_counts": group_counts,
        "group_label_zh": group_label_zh,
        "tier_matrix": tier_matrix,
        "destructive_set": derived_destructive,
        "needs_window_set": needs_window_set,
        "desc_source_counts": desc_source_counts,
        "nodoc_total": nodoc_total,
        "nodoc_source_counts": nodoc_source_counts,
        "loose_fallbacks": rust_index.loose_fallbacks,
        "catalog_rs_info": cat_info,
    }


def print_build_report(built: dict) -> None:
    print("[gen_mcp_catalog] 目录自身硬断言全部通过（700 canonical 1:1、参数 100% 对齐、组计数精确、needs_window==11、五套名字零冲突、schema 全部合法）")
    print("\n分组命令数与「分组 × tier」矩阵：")
    header = f"{'group':<14} {'ReadOnly':>8} {'LightControl':>12} {'SystemWrite':>11} {'Destructive':>11} {'total':>7}"
    print(header)
    print("-" * len(header))
    tm = built["tier_matrix"]
    totals = Counter()
    for g in EXPECTED_GROUP_COUNTS:
        row = tm[g]
        cnt = built["group_counts"][g]
        assert sum(row.values()) == cnt == EXPECTED_GROUP_COUNTS[g]
        print(f"{g:<14} {row['ReadOnly']:>8} {row['LightControl']:>12} {row['SystemWrite']:>11} {row['Destructive']:>11} {cnt:>7}")
        for t in TIERS:
            totals[t] += row[t]
    print("-" * len(header))
    print(f"{'TOTAL':<14} {totals['ReadOnly']:>8} {totals['LightControl']:>12} {totals['SystemWrite']:>11} {totals['Destructive']:>11} {sum(totals.values()):>7}")

    dset = built["destructive_set"]
    print(f"\nDestructive 集合共 {len(dset)} 项（规则推导结果，唯一权威）：")
    for c in sorted(dset):
        print(f"  - {c}")

    ds = built["desc_source_counts"]
    ns = built["nodoc_source_counts"]
    print("\n描述来源统计（全 700 项）：")
    print(f"  CURATED_DESC_ZH 显式中文覆盖: {ds['curated']}")
    print(f"  领域中文模板（hotkey/music_api）: {ds['template']}")
    print(f"  原函数 /// 首段文档: {ds['doc']}")
    print(f"  通用中文兜底模板: {ds['fallback']}")
    print(f"  无 /// 文档命令共 {built['nodoc_total']} 项，其中：覆盖表命中 {ns['curated']}、领域模板命中 {ns['template']}、兜底模板命中 {ns['fallback']}（无 doc 三类之和 == 总数，已断言）")
    assert ns["curated"] + ns["template"] + ns["fallback"] == built["nodoc_total"]

    lf = built["loose_fallbacks"]
    total_loose = sum(lf.values())
    print(f"\n宽松 {{}} schema 回退汇总（信息性，不失败）：总回退次数 {total_loose}，涉及 {len(lf)} 个类型描述：")
    for k, v in lf.most_common(20):
        print(f"  {v:>3} × {k}")


def run_check(built: dict) -> int:
    errors: list[str] = []
    norm_disk = None

    # 1. 磁盘 catalog_generated.rs 逐字节（归一 LF）对比
    if not OUT_PATH.is_file():
        errors.append(f"磁盘文件不存在: {OUT_PATH}，请先运行生成模式")
    else:
        disk_text = OUT_PATH.read_bytes().decode("utf-8").replace("\r\n", "\n")
        gen_text = built["rust_text"].replace("\r\n", "\n")
        norm_disk = disk_text
        if disk_text != gen_text:
            dl = disk_text.splitlines()
            gl = gen_text.splitlines()
            diff_lines = []
            max_n = max(len(dl), len(gl))
            shown = 0
            for idx in range(max_n):
                a = dl[idx] if idx < len(dl) else "<EOF>"
                b = gl[idx] if idx < len(gl) else "<EOF>"
                if a != b:
                    diff_lines.append(f"  line {idx + 1}: disk={a[:120]!r} gen={b[:120]!r}")
                    shown += 1
                    if shown >= 8:
                        break
            errors.append(
                "catalog_generated.rs 与生成器输出不一致（前几个差异行如下）。"
                "请运行 python -I -B -X utf8 scripts/gen_mcp_catalog.py 重新生成：\n" + "\n".join(diff_lines)
            )

    # 2. catalog.rs 交叉检查（生成自检已做，这里显式记录结果）
    cat_errors = check_catalog_rs_contracts(
        built["catalog_rs_info"], built["supported_set"],
        {e["bare"]: e["group"] for e in built["entries"]},
    )
    errors.extend(cat_errors)

    # 3. curated.rs 交叉检查
    curated_raw = CURATED_RS_PATH.read_text(encoding="utf-8")
    hl_names_list, curated_errors = parse_and_check_curated_rs(curated_raw, built["destructive_set"])
    errors.extend(curated_errors)

    # 4. 五套名字全局两两不相交（使用 curated.rs 实际解析出的 HIGH_LEVEL_SPECS 名字；若为空则同时报大小错误）
    raw_names = {e["canonical"].replace("::", "_") for e in built["entries"]}
    agg_names = {a["tool_name"] for a in built["catalog_rs_info"]["aggregates"]}
    hl_set = set(hl_names_list)
    curated_names = {t for t, _ in built["catalog_rs_info"]["curated_backend_spec"]}
    errors.extend(check_five_name_sets(raw_names, agg_names, hl_set, curated_names, set(META_TOOL_NAMES)))

    if errors:
        print(f"[gen_mcp_catalog --check] 失败：共 {len(errors)} 项问题：", file=sys.stderr)
        for i, err in enumerate(errors, 1):
            print(f"  [{i}] {err}", file=sys.stderr)
        if "TEMPORARY CONTRACT STUB" in curated_raw:
            print("[gen_mcp_catalog --check] 提示：检测到 curated.rs 含 TEMPORARY CONTRACT STUB（并行 agent 尚未写完），其 HIGH_LEVEL_SPECS / DESTRUCTIVE_IMPACT 相关失败属预期中间态。", file=sys.stderr)
        return 1

    print("[gen_mcp_catalog --check] 全部通过：catalog_generated.rs 与内存重算逐字节一致，catalog.rs / curated.rs 交叉校验与五套名字零冲突全部通过。")
    return 0


def main() -> int:
    parser = argparse.ArgumentParser(description="NexBox MCP catalog 静态生成器（stdlib only，不调用编译器/网络）")
    parser.add_argument("--check", action="store_true", help="只读校验模式：不写盘，比较磁盘文件并交叉校验 catalog.rs 与 curated.rs")
    args = parser.parse_args()

    built = build_catalog()
    print_build_report(built)

    if args.check:
        return run_check(built)

    # 所有断言全部通过后才写同目录临时文件并原子替换
    out_bytes = built["rust_text"].encode("utf-8")
    tmp_path = OUT_PATH.with_name(OUT_PATH.name + ".tmp")
    try:
        tmp_path.write_bytes(out_bytes)
        os.replace(tmp_path, OUT_PATH)
    finally:
        if tmp_path.exists():
            try:
                tmp_path.unlink()
            except OSError:
                pass

    verify_bytes = OUT_PATH.read_bytes()
    assert verify_bytes == out_bytes, "写入后的 catalog_generated.rs 字节与内存结果不一致"
    print(f"\n已生成 {OUT_PATH}（{len(built['entries'])} 条 GeneratedCommand，{len(out_bytes)} 字节，LF 换行）")
    return 0


if __name__ == "__main__":
    sys.exit(main())
