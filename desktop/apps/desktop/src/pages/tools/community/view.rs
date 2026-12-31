//! 1:1 `CommunityToolSection` & `CommunityToolCard` from `src/components/community-tools/community-tool-section.tsx`.

use rune::{col, el, icon, row, text, Color, El, TextEdit, Tx};

use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, ts, ts_lh};
use crate::ui::{self, InputSize, SelectOption};

use super::{is_author, open_submit, pick_download_dir, refresh_community, CommunityState, CommunityTool};
use crate::pages::tools::tool_card::{
    badge, badge_custom, divider_mb, liquid_tool_card, round_icon_btn, solid_btn_ex, spinner_at, url_image_contain,
};

fn edit_comm_search(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.tools.community.search
}

fn glyph_for_category(category: &str) -> &'static rune::Icon {
    const MAP: [(&str, &rune::Icon); 9] = [
        ("处理器", &icons::Cpu),
        ("显卡", &icons::Monitor),
        ("显示器", &icons::Monitor),
        ("硬盘", &icons::HardDrive),
        ("内存", &icons::MemoryStick),
        ("外设", &icons::MousePointer),
        ("游戏", &icons::Gamepad2),
        ("系统", &icons::Settings2),
        ("综合", &icons::Boxes),
    ];
    for &(k, v) in MAP.iter() {
        if category.contains(k) {
            return v;
        }
    }
    &icons::Wrench
}

fn community_tool_card(
    tool: &CommunityTool,
    category_color: Color,
    is_author_view: bool,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let icon_color = if pal.dark { hex(0xCCCCCC) } else { hex(0x2D3748) };
    let title_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let desc_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };

    let installed = tool.install_status == "installed";
    let glyph = glyph_for_category(&tool.category);

    let mut overlays: Vec<El> = Vec::new();
    if is_author_view {
        let tool_del = tool.clone();
        let del_btn = round_icon_btn(
            icon(&icons::Trash2, 12.0).color(pal.red),
            22.0,
            pal.red_bg,
            s,
            move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.tools.community.delete_tool = Some(tool_del.clone());
            },
        )
        .help("删除");
        overlays.push(del_btn.pin(None, Some(8.0), Some(8.0), None).raise());
    }

    let icon_inner: El = match tool.icon_url.as_deref().filter(|u| !u.is_empty()) {
        Some(url) => match url_image_contain(url, 32.0, 32.0, 64.0) {
            Some(im) => im,
            None => icon(glyph, 24.0).color(icon_color),
        },
        None => icon(glyph, 24.0).color(icon_color),
    };

    let icon_box = row()
        .size(48.0, 48.0)
        .radius(16.0)
        .continuous_corners()
        .center()
        .fill(if pal.dark { hex(0x222222) } else { hex(0xEDF2F7) })
        .clip_rounded(16.0)
        .child(icon_inner);

    let title_row = row()
        .w_full()
        .items_start()
        .justify_between()
        .gap(8.0)
        .mb(4.0)
        .child(text(tool.name.clone()).font(ts(14.0, 600.0)).color(title_color).shrink().truncate())
        .child(badge(tool.category.clone(), "purple", "subtle", s).shrink_by(0.0));

    let desc = tool.description.clone().filter(|s| !s.is_empty()).unwrap_or_else(|| "-".to_string());

    let mut tags_row = row().gap(4.0).flex_wrap().items_center();
    for tag in tool.tags.iter().take(3) {
        tags_row = tags_row.child(badge(tag.clone(), "gray", "outline", s));
    }

    let mut body = col()
        .grow(1.0)
        .w_full()
        .child(title_row)
        .child(
            text(desc)
                .font(ts_lh(12.0, 400.0, 16.0))
                .color(desc_color)
                .max_lines(2)
                .w_full()
                .mb(4.0),
        )
        .child(tags_row);

    if let Some(author) = tool.author.as_deref().filter(|a| !a.is_empty()) {
        body = body.child(
            text(format!("@{author}"))
                .font(ts(12.0, 400.0))
                .color(category_color)
                .mt(4.0),
        );
    }

    let status_color = if installed { hex(0x38A169) } else { hex(0x63B3ED) }; // green.500 / blue.400
    body = body.child(
        row()
            .items_center()
            .gap(4.0)
            .mt(8.0)
            .child(icon(if installed { &icons::Play } else { &icons::Download }, 12.0).color(status_color))
            .child(
                text(if installed { "已下载" } else { "未下载" }.to_string())
                    .font(ts(12.0, 400.0))
                    .color(status_color),
            ),
    );

    let content = col()
        .w_full()
        .items_start()
        .gap(12.0)
        .child(icon_box)
        .child(body);

    let tool_click = tool.clone();
    liquid_tool_card(content, "md", overlays, s, move |s: &mut AppState, _tx: &mut Tx| {
        s.pages.tools.community.detail_tool = Some(tool_click.clone());
    })
}

pub fn filtered_tools(c: &CommunityState) -> Vec<CommunityTool> {
    let q = c.search.text.trim().to_lowercase();
    c.tools
        .iter()
        .filter(|tool| {
            if c.category_filter != "all" && tool.category != c.category_filter {
                return false;
            }
            if !q.is_empty() {
                let name_ok = tool.name.to_lowercase().contains(&q);
                let desc_ok = tool.description.as_deref().map(|d| d.to_lowercase().contains(&q)).unwrap_or(false);
                let tag_ok = tool.tags.iter().any(|t| t.to_lowercase().contains(&q));
                if !(name_ok || desc_ok || tag_ok) {
                    return false;
                }
            }
            true
        })
        .cloned()
        .collect()
}

pub fn section_view(s: &AppState) -> El {
    let c = &s.pages.tools.community;
    let pal = s.pal();
    let section_title_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let desc_sub = if pal.dark { hex(0x999999) } else { hex(0x718096) };
    let divider_color = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };

    // Top header row.
    let mut header = row()
        .w_full()
        .items_center()
        .gap(12.0)
        .mb(16.0)
        .child(text(t("tools.community.title")).font(ts(18.0, 700.0)).color(section_title_color))
        .child(badge_custom(t("tools.community.tag"), pal.accent.alpha(0.125), pal.accent, s))
        .child(badge_custom("BETA", pal.accent, pal.accent_fg, s))
        .child(badge(c.tools.len().to_string(), "gray", "subtle", s))
        .child(el().grow(1.0));

    // Refresh IconButton (sm ghost, accent icon, loading state).
    let refresh_btn = row()
        .size(32.0, 32.0)
        .radius(16.0)
        .continuous_corners()
        .center()
        .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
        .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
        .help("refresh")
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            if !s.pages.tools.community.loading {
                refresh_community(s);
            }
        })
        .child(if c.loading {
            spinner_at(16.0, pal.accent, s.now)
        } else {
            icon(&icons::RefreshCw, 16.0).color(pal.accent)
        });
    header = header.child(refresh_btn);

    if c.login_logged_in {
        if let Some(user) = &c.login_user {
            let login_btn = solid_btn_ex(
                &user.login,
                Some(icon(&icons::User, 15.0).color(pal.accent)),
                Color::TRANSPARENT,
                pal.accent,
                pal.hover,
                None,
                32.0,
                12.0,
                14.0,
                true,
                s,
                false,
                |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.tools.community.login_open = true;
                },
            );
            header = header.child(login_btn);
        } else {
            header = header.child(default_login_btn(s));
        }
    } else {
        header = header.child(default_login_btn(s));
    }

    header = header.child(solid_btn_ex(
        &t("tools.community.submitBtn"),
        Some(icon(&icons::Plus, 15.0).color(pal.accent_fg)),
        pal.accent,
        pal.accent_fg,
        pal.accent_hover,
        None,
        32.0,
        12.0,
        14.0,
        true,
        s,
        false,
        |s: &mut AppState, _tx: &mut Tx| open_submit(s),
    ));

    // Download dir row.
    let change_dir_btn = solid_btn_ex(
        &t("tools.community.changeDir"),
        None,
        Color::TRANSPARENT,
        pal.accent,
        pal.accent.alpha(0.08),
        Some(pal.accent),
        24.0,
        8.0,
        12.0,
        false,
        s,
        false,
        |_s: &mut AppState, _tx: &mut Tx| pick_download_dir(),
    );

    let dir_row = row()
        .w_full()
        .items_center()
        .gap(12.0)
        .mb(16.0)
        .child(text(t("tools.community.downloadDir")).font(ts(14.0, 500.0)).color(section_title_color))
        .child(text(c.download_dir.clone()).font(ts(12.0, 400.0)).color(desc_sub).truncate().max_w(340.0))
        .child(change_dir_btn);

    // Filter row (category select + search input).
    let mut options = vec![SelectOption::new("all", t("tools.community.allCategories"))];
    for cat in &c.categories {
        options.push(SelectOption::new(cat.clone(), cat.clone()));
    }
    let select = ui::custom_select(
        "comm-category-select",
        &c.category_filter,
        &options,
        150.0,
        s,
        |s: &mut AppState, v: String, _tx: &mut Tx| {
            s.pages.tools.community.category_filter = v;
        },
    );

    let search_el = ui::input_sized(
        "comm-search-input",
        &c.search,
        &t("tools.community.search"),
        InputSize::Sm,
        s,
        edit_comm_search,
    );

    let filter_row = row()
        .w_full()
        .items_center()
        .gap(12.0)
        .mb(16.0)
        .child(select)
        .child(col().grow(1.0).max_w(320.0).child(search_el));

    let mut root = col()
        .w_full()
        .mb(32.0)
        .child(header)
        .child(divider_mb(s, 16.0))
        .child(dir_row)
        .child(filter_row);

    if let Some(err) = &c.error {
        root = root.child(
            text(format!("{}：{}", t("tools.community.loadFailed"), err))
                .font(ts(14.0, 400.0))
                .color(hex(0xFC8181)) // red.400
                .mb(12.0)
                .wrap(),
        );
    }

    if c.loading {
        let loading_row = row()
            .items_center()
            .gap(12.0)
            .child(spinner_at(20.0, pal.accent, s.now))
            .child(
                text("正在获取社区工具...".to_string())
                    .font(ts(14.0, 400.0))
                    .color(if pal.dark { hex(0xCCCCCC) } else { hex(0x4A5568) }),
            );
        root = root.child(row().w_full().justify_center().py(40.0).child(loading_row));
    }

    let filtered = filtered_tools(c);

    if !c.loading && filtered.is_empty() {
        let icon_color = if pal.dark { hex(0xCCCCCC) } else { hex(0x2D3748) };
        let empty_box = col()
            .w_full()
            .py(40.0)
            .items_center()
            .radius(24.0)
            .continuous_corners()
            .border(1.0, divider_color)
            .child(icon(&icons::Wrench, 32.0).color(icon_color).opacity(0.5))
            .child(text(t("tools.community.empty")).font(ts(14.0, 400.0)).color(section_title_color).mt(8.0))
            .child(
                el()
                    .mt(12.0)
                    .child(solid_btn_ex(
                        &t("tools.community.submitBtn"),
                        Some(icon(&icons::Plus, 14.0).color(pal.accent_fg)),
                        pal.accent,
                        pal.accent_fg,
                        pal.accent_hover,
                        None,
                        32.0,
                        12.0,
                        14.0,
                        true,
                        s,
                        false,
                        |s: &mut AppState, _tx: &mut Tx| open_submit(s),
                    )),
            );
        root = root.child(empty_box);
    }

    if !c.loading && !filtered.is_empty() {
        let mut grid = col().w_full().auto_fill_columns(240.0).gap(16.0);
        for tool in &filtered {
            let author_view = is_author(c, tool);
            grid = grid.child(community_tool_card(tool, pal.accent, author_view, s));
        }
        root = root.child(grid);
    }

    root
}

fn default_login_btn(s: &AppState) -> El {
    let pal = s.pal();
    solid_btn_ex(
        &t("tools.community.login"),
        Some(icon(&icons::LogIn, 15.0).color(pal.accent_fg)),
        pal.accent,
        pal.accent_fg,
        pal.accent_hover,
        None,
        32.0,
        12.0,
        14.0,
        true,
        s,
        false,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.tools.community.login_open = true;
        },
    )
}
