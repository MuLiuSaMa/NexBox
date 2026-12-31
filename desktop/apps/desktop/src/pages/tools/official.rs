//! 1:1 `OfficialToolSection` from `src/pages/ToolsPage.tsx` (`activeCategory` 恒为 `"all"`)。

use rune::{col, icon, row, text, El, Tx };

use crate::i18n::t;
use crate::state::AppState;
use crate::theme::{hex, ts, ts_lh};

use super::tool_card::{badge_custom, bundled_asset, divider_mb, liquid_tool_card, open_url};
use crate::icons;

pub struct OfficialItem {
    pub img_stem: &'static str,
    pub fallback_icon: &'static rune::Icon,
    pub br6: bool,
    pub title: &'static str,
    pub desc_key: Option<&'static str>,
    pub desc_lit: Option<&'static str>,
    pub rec_badge: bool,
    pub url: &'static str,
}

fn section_heading(label: &str, badge: Option<El>, s: &AppState) -> El {
    let pal = s.pal();
    let mut r = row()
        .items_center()
        .gap(12.0)
        .mb(16.0)
        .child(text(label.to_string()).font(ts(18.0, 700.0)).color(if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }));
    if let Some(b) = badge {
        r = r.child(b);
    }
    r
}

fn official_card(item: &OfficialItem, s: &AppState) -> El {
    let pal = s.pal();
    let icon_color = if pal.dark { hex(0xCCCCCC) } else { hex(0x2D3748) }; // gray.700 / #cccccc
    let title_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }; // gray.800 / #ffffff
    let desc_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) }; // gray.500

    let icon_img: Option<El> = if item.img_stem == "epic-games-themed" {
        bundled_asset(if pal.dark { "epic-games-dark" } else { "epic-games" })
    } else {
        bundled_asset(item.img_stem)
    };
    let inner_icon: El = match icon_img {
        Some(im) => {
            if item.br6 {
                im.radius(6.0).clip_rounded(6.0)
            } else {
                im
            }
        }
        None => icon(item.fallback_icon, 24.0).color(icon_color),
    };

    let icon_box = row()
        .size(48.0, 48.0)
        .radius(16.0)
        .continuous_corners()
        .center()
        .fill(if pal.dark { hex(0x222222) } else { hex(0xEDF2F7) }) // gray.100 / #222222
        .clip_rounded(16.0)
        .child(inner_icon);

    let mut title_row = row()
        .w_full()
        .items_start()
        .justify_between()
        .gap(8.0)
        .mb(4.0)
        .child(text(item.title.to_string()).font(ts(14.0, 600.0)).color(title_color).shrink());
    if item.rec_badge {
        title_row = title_row.child(
            badge_custom(t("tools.recommended"), pal.accent.alpha(0.125), pal.accent, s)
                .shrink_by(0.0),
        );
    }

    let desc = item
        .desc_key
        .map(|k| t(k))
        .or_else(|| item.desc_lit.map(|s| s.to_string()))
        .unwrap_or_default();

    let body = col()
        .grow(1.0)
        .w_full()
        .child(title_row)
        .child(text(desc).font(ts_lh(12.0, 400.0, 16.0)).color(desc_color).wrap().w_full());

    let content = col()
        .w_full()
        .items_start()
        .gap(12.0)
        .child(icon_box)
        .child(body);

    let url = item.url;
    liquid_tool_card(content, "md", Vec::new(), s, move |_s: &mut AppState, _tx: &mut Tx| {
        open_url(url);
    })
}

pub fn official_section_view(s: &AppState) -> El {
    let pal = s.pal();
    let rec_header_badge = badge_custom(t("tools.recommended"), pal.accent.alpha(0.125), pal.accent, s);

    let mut products_grid = col().w_full().auto_fill_columns(240.0).gap(16.0).mb(32.0);
    for item in OFFICIAL_PRODUCTS {
        products_grid = products_grid.child(official_card(item, s));
    }

    let mut tools_grid = col().w_full().auto_fill_columns(240.0).gap(16.0);
    for item in OFFICIAL_TOOLS {
        tools_grid = tools_grid.child(official_card(item, s));
    }

    col()
        .w_full()
        .mb(32.0)
        .child(section_heading(&t("tools.officialProducts"), None, s))
        .child(divider_mb(s, 16.0))
        .child(products_grid)
        .child(section_heading(&t("tools.officialTools"), Some(rec_header_badge), s))
        .child(divider_mb(s, 16.0))
        .child(tools_grid)
}

pub static OFFICIAL_PRODUCTS: &[OfficialItem] = &[
    OfficialItem { img_stem: "meowcode", fallback_icon: &icons::Bot, br6: true, title: "MeowCode", desc_key: None, desc_lit: Some("开源的可自主修改架构的Agent。对Token用量和缓存命中率进行大幅优化。"), rec_badge: false, url: "https://meowcode.cn/" },
    OfficialItem { img_stem: "openmd", fallback_icon: &icons::BookOpen, br6: true, title: "OpenMD", desc_key: None, desc_lit: Some("开源的Markdown阅读器。任何内容都可完美显示，UI美观，快速。"), rec_badge: false, url: "https://openmd.nexbox.cn/" },
];

pub static OFFICIAL_TOOLS: &[OfficialItem] = &[
    OfficialItem { img_stem: "watt-toolkit", fallback_icon: &icons::Network, br6: false, title: "Watt Toolkit", desc_key: None, desc_lit: Some("Steam++ 全能网络加速工具，开源免费、支持 GitHub/Steam 等加速。"), rec_badge: true, url: "https://steampp.net/" },
    OfficialItem { img_stem: "pyisland", fallback_icon: &icons::ExternalLink, br6: false, title: "Pyisland", desc_key: None, desc_lit: Some("Windows 灵动岛新时代 — 打造现代控制中心"), rec_badge: true, url: "https://silenthim.top/" },
    OfficialItem { img_stem: "tuba", fallback_icon: &icons::ExternalLink, br6: false, title: "图吧工具箱-CE", desc_key: None, desc_lit: Some("WinUI 3 原生 · 完全免费 · 开源 PC 硬件检测利器"), rec_badge: true, url: "https://tubawinui3.cn/" },
    OfficialItem { img_stem: "mctier", fallback_icon: &icons::ExternalLink, br6: false, title: "MCTier", desc_key: Some("tools.mctierDesc"), desc_lit: None, rec_badge: true, url: "https://mctier.pmhs.top/" },
    OfficialItem { img_stem: "sjmcl", fallback_icon: &icons::ExternalLink, br6: false, title: "SJMCL", desc_key: Some("tools.sjmclDesc"), desc_lit: None, rec_badge: true, url: "https://mc.sjtu.cn/sjmcl/" },
    OfficialItem { img_stem: "axolotl", fallback_icon: &icons::ExternalLink, br6: false, title: "Axolotl Launcher", desc_key: None, desc_lit: Some("Tauri v2 · Rust · Vue 3 免费、开源、无广告的跨平台 Minecraft Java 版启动器"), rec_badge: true, url: "https://axlmc.org/" },
    OfficialItem { img_stem: "ddegame", fallback_icon: &icons::ExternalLink, br6: false, title: "东东电竞", desc_key: Some("tools.ddegameDesc"), desc_lit: None, rec_badge: true, url: "https://www.ddegame.cn/" },
    OfficialItem { img_stem: "huorong", fallback_icon: &icons::Shield, br6: false, title: "火绒安全", desc_key: Some("tools.huorongDesc"), desc_lit: None, rec_badge: true, url: "https://www.huorong.cn/" },
    OfficialItem { img_stem: "steam", fallback_icon: &icons::ExternalLink, br6: false, title: "Steam", desc_key: Some("tools.steamDesc"), desc_lit: None, rec_badge: true, url: "https://store.steampowered.com/" },
    OfficialItem { img_stem: "epic-games-themed", fallback_icon: &icons::ExternalLink, br6: false, title: "Epic Games", desc_key: Some("tools.epicGamesDesc"), desc_lit: None, rec_badge: true, url: "https://www.epicgames.com/" },
    OfficialItem { img_stem: "nvidia-app", fallback_icon: &icons::ExternalLink, br6: false, title: "NVIDIA APP", desc_key: Some("tools.nvidiaAppDesc"), desc_lit: None, rec_badge: true, url: "https://www.nvidia.cn/software/nvidia-app/" },
    OfficialItem { img_stem: "pcl2", fallback_icon: &icons::ExternalLink, br6: false, title: "PCL2", desc_key: Some("tools.pcl2Desc"), desc_lit: None, rec_badge: true, url: "https://ifdian.net/a/LTcat" },
    OfficialItem { img_stem: "obs", fallback_icon: &icons::ExternalLink, br6: false, title: "OBS Studio", desc_key: Some("tools.obsDesc"), desc_lit: None, rec_badge: true, url: "https://obsproject.com/download" },
    OfficialItem { img_stem: "wallpaper", fallback_icon: &icons::ExternalLink, br6: false, title: "Wallpaper Engine", desc_key: None, desc_lit: Some("在 Windows 桌面上使用精美绝伦的动态壁纸。"), rec_badge: true, url: "https://www.wallpaperengine.io/zh-hans" },
    OfficialItem { img_stem: "tiez", fallback_icon: &icons::ExternalLink, br6: false, title: "TieZ", desc_key: None, desc_lit: Some("开源美观剪切板工具"), rec_badge: true, url: "https://tiez.name666.top/zh/" },
    OfficialItem { img_stem: "mr", fallback_icon: &icons::ExternalLink, br6: false, title: "Mineradio", desc_key: None, desc_lit: Some("随音乐律动的沉浸式可视化音乐播放器，把每一首歌，变成一场只属于你的私人视觉演出。"), rec_badge: true, url: "https://mineradio.cn/" },
    OfficialItem { img_stem: "deepseek", fallback_icon: &icons::Bot, br6: false, title: "DeepSeek Harness", desc_key: Some("tools.deepseekHarnessDesc"), desc_lit: None, rec_badge: true, url: "https://www.deepseek.com/harness/" },
    OfficialItem { img_stem: "lingtab", fallback_icon: &icons::ExternalLink, br6: false, title: "灵动标签", desc_key: Some("tools.lingtabDesc"), desc_lit: None, rec_badge: true, url: "https://lingtab.nexbox.top/" },
    OfficialItem { img_stem: "lx", fallback_icon: &icons::ExternalLink, br6: false, title: "落雪音乐", desc_key: Some("tools.lxmusicDesc"), desc_lit: None, rec_badge: true, url: "https://lxmusic.toside.cn/" },
    OfficialItem { img_stem: "gamepp", fallback_icon: &icons::Bot, br6: false, title: "游戏加加", desc_key: Some("tools.gameppDesc"), desc_lit: None, rec_badge: true, url: "https://gamepp.com/" },
    OfficialItem { img_stem: "sdx", fallback_icon: &icons::MousePointer, br6: false, title: "鼠大侠", desc_key: Some("tools.shudaxiaDesc"), desc_lit: None, rec_badge: true, url: "https://www.shudaxia.com/" },
    OfficialItem { img_stem: "mouse-idle", fallback_icon: &icons::ExternalLink, br6: false, title: "鼠鼠格式", desc_key: None, desc_lit: Some("一款鼠鼠主题、可离线使用的 Windows 文件格式转换工具。"), rec_badge: true, url: "https://github.com/LaoFeng-mouse/flyingmouse-format" },
];
