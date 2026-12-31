//! 弹窗集合：1:1 `GitCodeLoginDialog`、`CommunityToolSubmitDialog` 以及 `community-tool-section.tsx` 中的全部 Modal / AlertDialog。

use rune::{col, icon, row, text, Color, El, ScrollSpec, SurfaceFit, Tx, el };

use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts};
use crate::ui::{self, ModalOpts};

use super::{
    confirm_delete, confirm_install, do_submit, format_time, logout, open_zip, start_login, CommunityTool,
};
use crate::pages::tools::tool_card::{badge, open_external_auto, solid_btn_ex, spinner_at};

fn modal_scroll_body(inner: El, max_h: f32) -> El {
    col()
        .w_full()
        .max_h(max_h)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(inner)
}

fn primary_btn(label: &str, ic: Option<El>, s: &AppState, disabled: bool, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let pal = s.pal();
    solid_btn_ex(label, ic, pal.accent, pal.accent_fg, pal.accent_hover, None, 32.0, 12.0, 14.0, true, s, disabled, on_press)
}

fn neutral_btn(label: &str, s: &AppState, disabled: bool, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let pal = s.pal();
    solid_btn_ex(
        label,
        None,
        if s.glass_on { if pal.dark { rgba(255, 255, 255, 0.16) } else { hex(0xEDF2F7) } } else { pal.solid_gray_bg() },
        pal.text,
        if s.glass_on { pal.hover } else { pal.solid_gray_hover() },
        None,
        32.0,
        12.0,
        14.0,
        true,
        s,
        disabled,
        on_press,
    )
}

fn danger_btn(label: &str, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    solid_btn_ex(label, None, hex(0xE53E3E), Color::WHITE, hex(0xC53030), None, 32.0, 12.0, 14.0, true, s, false, on_press)
}

fn ghost_btn(label: &str, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let pal = s.pal();
    solid_btn_ex(label, None, Color::TRANSPARENT, pal.text, pal.hover, None, 32.0, 12.0, 14.0, true, s, false, on_press)
}

fn detail_row(label: &str, value: &str, s: &AppState) -> El {
    let pal = s.pal();
    let val_color = if pal.dark { hex(0xCCCCCC) } else { hex(0x4A5568) }; // gray.600 / #cccccc
    row()
        .w_full()
        .items_start()
        .gap(8.0)
        .child(
            text(label.to_string())
                .font(ts(14.0, 400.0))
                .color(pal.text)
                .opacity(0.6)
                .w(64.0)
                .shrink_by(0.0),
        )
        .child(text(value.to_string()).font(ts(14.0, 400.0)).color(val_color).wrap().grow(1.0).min_w(0.0))
}

fn avatar_el(c_login_data: Option<&str>, avatar_url: Option<&str>, login_name: &str, s: &AppState) -> El {
    let pal = s.pal();
    let src = c_login_data.or(avatar_url);
    if let Some(src) = src {
        if let Some(cache) = crate::images::ImgCache::global() {
            if let Some(px) = cache.resolve(src, 96.0) {
                return el().size(48.0, 48.0).radius(999.0).clip_rounded(999.0).pixels_fit(&px, SurfaceFit::Fill);
            }
        }
    }
    let initial = login_name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    row()
        .size(48.0, 48.0)
        .radius(999.0)
        .center()
        .fill(pal.accent)
        .child(text(initial).font(ts(16.0, 600.0)).color(pal.accent_fg))
}

fn download_source_text(tool: &CommunityTool) -> &'static str {
    if tool.download_url.as_deref().map(|s| !s.is_empty()).unwrap_or(false) {
        "外部链接"
    } else if tool.file.as_deref().map(|s| !s.is_empty()).unwrap_or(false) {
        "仓库压缩包"
    } else {
        "-"
    }
}

pub fn overlays(s: &AppState, now: f64) -> Vec<El> {
    let pal = s.pal();
    let c = &s.pages.tools.community;
    let mut out: Vec<El> = Vec::new();
    let desc_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let title_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };

    // 1. GitCodeLoginDialog
    if c.login_open {
        let already = c.login_logged_in && c.login_user.is_some();
        let mut body_col = col().w_full().gap(16.0).child(
            text(t("tools.community.loginDesc")).font(ts(14.0, 400.0)).color(desc_color).wrap(),
        );

        if let Some(user) = c.login_user.as_ref().filter(|_| already) {
            body_col = body_col.child(
                row()
                    .items_center()
                    .gap(12.0)
                    .child(avatar_el(user.avatar_data.as_deref(), user.avatar_url.as_deref(), &user.login, s))
                    .child(
                        col()
                            .items_start()
                            .child(text(user.login.clone()).font(ts(16.0, 600.0)).color(title_color))
                            .child(text(t("tools.community.loggedIn")).font(ts(12.0, 400.0)).color(hex(0x38A169))),
                    ),
            );
        } else {
            let status_txt = if c.connecting { t("tools.community.connecting") } else { t("tools.community.notLoggedIn") };
            body_col = body_col.child(
                row()
                    .items_center()
                    .gap(12.0)
                    .child(icon(&icons::LogIn, 24.0).color(pal.text))
                    .child(text(status_txt).font(ts(14.0, 400.0)).color(desc_color)),
            );
        }

        let footer_btn = if already {
            solid_btn_ex(
                &t("tools.community.logout"),
                Some(icon(&icons::LogOut, 16.0).color(pal.red)),
                Color::TRANSPARENT,
                pal.red,
                pal.red_bg,
                None,
                32.0,
                12.0,
                14.0,
                true,
                s,
                false,
                |s: &mut AppState, _tx: &mut Tx| logout(s),
            )
        } else {
            let ic = if c.connecting {
                spinner_at(16.0, pal.accent_fg, now)
            } else {
                icon(&icons::LogIn, 16.0).color(pal.accent_fg)
            };
            primary_btn(&t("tools.community.authorize"), Some(ic), s, c.connecting, |s: &mut AppState, _tx: &mut Tx| {
                start_login(s);
            })
        };

        out.push(ui::modal(
            &t("tools.community.loginTitle"),
            body_col,
            Some(footer_btn),
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.tools.community.login_open = false;
            },
        ));
    }

    // 2. CommunityToolSubmitDialog
    if c.submit_open {
        let body = modal_scroll_body(super::form::submit_form_body(s, now), 470.0);
        let can_submit = c.form.has_required() && !c.submitting;
        let submit_ic: El = if c.submitting {
            spinner_at(16.0, pal.accent_fg, now)
        } else {
            icon(&icons::Link2, 16.0).color(pal.accent_fg)
        };
        let footer = row()
            .justify_end()
            .gap(12.0)
            .child(ghost_btn_disabled(&t("tools.community.cancel"), s, c.submitting, |s: &mut AppState, _tx: &mut Tx| {
                s.pages.tools.community.submit_open = false;
            }))
            .child(primary_btn(&t("tools.community.submitPr"), Some(submit_ic), s, !can_submit, |s: &mut AppState, _tx: &mut Tx| {
                do_submit(s);
            }));

        out.push(ui::modal_styled(
            &t("tools.community.submitTitle"),
            body,
            Some(footer),
            s,
            ModalOpts { max_w: 576.0, show_close: !c.submitting, ..Default::default() },
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.tools.community.submit_open = false;
            },
        ));
    }

    // 3. Detail Modal (placed before install AlertDialog so install confirm stacks above it).
    if let Some(detail_ref) = &c.detail_tool {
        let live = c
            .tools
            .iter()
            .find(|x| x.id == detail_ref.id && x.category == detail_ref.category)
            .cloned()
            .unwrap_or_else(|| detail_ref.clone());

        let mut header_left = row()
            .items_center()
            .gap(8.0)
            .child(text(live.name.clone()).font(ts(18.0, 600.0)).color(title_color))
            .child(badge(live.category.clone(), "purple", "subtle", s));

        let mut header_row = row().w_full().items_center().justify_between().mb(12.0);
        if c.installing {
            header_left = header_left.shrink();
            header_row = header_row.child(header_left);
        } else {
            header_left = header_left.shrink();
            let close_btn = row()
                .size(28.0, 28.0)
                .radius(8.0).continuous_corners()
                .center()
                .fill(Color::TRANSPARENT)
                .hover(pal.hover)
                .on_press(|s: &mut AppState, _tx: &mut Tx| {
                    s.pages.tools.community.detail_tool = None;
                })
                .child(crate::ui::controls::close_glyph(&pal));
            header_row = header_row.child(header_left).child(close_btn);
        }

        let mut body_col = col().w_full().child(header_row);
        if let Some(desc) = live.description.as_deref().filter(|d| !d.is_empty()) {
            let dc = if pal.dark { hex(0xCCCCCC) } else { hex(0x2D3748) };
            body_col = body_col.child(text(desc.to_string()).font(ts(14.0, 400.0)).color(dc).wrap().mb(12.0));
        }

        let mut rows = col().w_full().gap(6.0);
        rows = rows
            .child(detail_row("分类", &live.category, s))
            .child(detail_row("版本", live.version.as_deref().unwrap_or("未知"), s))
            .child(detail_row("发布者", live.publisher.as_deref().unwrap_or("未知"), s))
            .child(detail_row("提交者", live.author.as_deref().unwrap_or("未知"), s))
            .child(detail_row("提交时间", &format_time(live.submitted_at.as_deref()), s))
            .child(detail_row("标签", &live.tags.join("  "), s))
            .child(detail_row("下载源", download_source_text(&live), s));

        // Homepage row.
        let homepage_right: El = match live.homepage.as_deref().filter(|h| !h.is_empty()) {
            Some(hp) => {
                let hp_owned = hp.to_string();
                row()
                    .items_center()
                    .gap(4.0)
                    .on_press(move |_s: &mut AppState, _tx: &mut Tx| open_external_auto(&hp_owned))
                    .child(icon(&icons::ExternalLink, 12.0).color(pal.accent))
                    .child(text(hp.to_string()).font(ts(12.0, 400.0)).color(pal.accent).wrap())
            }
            None => text("-".to_string()).font(ts(14.0, 400.0)).color(if pal.dark { hex(0xCCCCCC) } else { hex(0x4A5568) }),
        };
        rows = rows.child(
            row()
                .w_full()
                .items_start()
                .gap(8.0)
                .child(text("官网".to_string()).font(ts(14.0, 400.0)).color(pal.text).opacity(0.6).w(64.0).shrink_by(0.0))
                .child(homepage_right),
        );
        body_col = body_col.child(rows);

        let footer: El = if c.installing {
            let pct_txt = c.install_percent.map(|p| format!("  {:.0}%", p)).unwrap_or_default();
            let msg = c.install_message.clone().unwrap_or_else(|| "下载中...".to_string());
            let bar = match c.install_percent {
                Some(p) => ui::progress_bar(p, 100.0, &pal, Some(pal.accent)),
                None => {
                    let pulse = (((now * 2.4).sin() * 0.5 + 0.5) * 60.0 + 20.0) as f32;
                    ui::progress_bar(pulse, 100.0, &pal, Some(pal.accent))
                }
            };
            col()
                .w_full()
                .gap(8.0)
                .child(bar)
                .child(text(format!("{msg}{pct_txt}")).font(ts(12.0, 400.0)).color(if pal.dark { hex(0xCCCCCC) } else { hex(0x4A5568) }))
        } else {
            let installed_now = live.install_status == "installed";
            let tool_for_btn = live.clone();
            let action_btn = if installed_now {
                primary_btn(
                    "打开",
                    Some(icon(&icons::Play, 15.0).color(pal.accent_fg)),
                    s,
                    false,
                    move |s: &mut AppState, _tx: &mut Tx| {
                        open_zip(s, &tool_for_btn);
                    },
                )
            } else {
                primary_btn(
                    "下载",
                    Some(icon(&icons::Download, 15.0).color(pal.accent_fg)),
                    s,
                    false,
                    move |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.tools.community.install_tool = Some(tool_for_btn.clone());
                    },
                )
            };
            row()
                .w_full()
                .justify_end()
                .items_center()
                .gap(12.0)
                .child(ghost_btn(&t("tools.community.close"), s, |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.tools.community.detail_tool = None;
                }))
                .child(action_btn)
        };

        out.push(ui::modal_styled(
            "",
            modal_scroll_body(body_col, 450.0),
            Some(footer),
            s,
            ModalOpts {
                max_w: 512.0,
                show_close: false,
                dismissable: !c.installing,
                ..Default::default()
            },
            |s: &mut AppState, _tx: &mut Tx| {
                if !s.pages.tools.community.installing {
                    s.pages.tools.community.detail_tool = None;
                }
            },
        ));
    }

    // 4. Install trust AlertDialog
    if let Some(install_tool) = &c.install_tool {
        let author = install_tool
            .author
            .clone()
            .unwrap_or_else(|| t("tools.community.unknownAuthor"));
        let body = text(format!("{} @{}", t("tools.community.trustWarning"), author))
            .font(ts(14.0, 400.0))
            .color(pal.text)
            .wrap();
        let footer = row()
            .justify_end()
            .gap(12.0)
            .child(neutral_btn(&t("tools.community.cancel"), s, false, |s: &mut AppState, _tx: &mut Tx| {
                s.pages.tools.community.install_tool = None;
            }))
            .child(primary_btn(&t("tools.community.confirmInstall"), None, s, false, |s: &mut AppState, _tx: &mut Tx| {
                confirm_install(s);
            }));
        out.push(ui::modal(
            &install_tool.name,
            body,
            Some(footer),
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.tools.community.install_tool = None;
            },
        ));
    }

    // 5. Delete confirm AlertDialog
    if c.delete_tool.is_some() {
        let body = text(t("tools.community.deleteDesc")).font(ts(14.0, 400.0)).color(pal.text).wrap();
        let footer = row()
            .justify_end()
            .gap(12.0)
            .child(neutral_btn(&t("tools.community.cancel"), s, false, |s: &mut AppState, _tx: &mut Tx| {
                s.pages.tools.community.delete_tool = None;
            }))
            .child(danger_btn(&t("tools.community.confirmDelete"), s, |s: &mut AppState, _tx: &mut Tx| {
                confirm_delete(s);
            }));
        out.push(ui::modal(
            &t("tools.community.deleteTitle"),
            body,
            Some(footer),
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.tools.community.delete_tool = None;
            },
        ));
    }

    // 6. Removing in-progress modal
    if c.removing {
        let body = row()
            .items_center()
            .gap(12.0)
            .pb(4.0)
            .child(spinner_at(20.0, pal.accent, now))
            .child(
                text(c.remove_progress.clone().unwrap_or_else(|| "正在提交删除请求...".to_string()))
                    .font(ts(14.0, 400.0))
                    .color(if pal.dark { hex(0xCCCCCC) } else { hex(0x4A5568) }),
            );
        out.push(ui::modal_styled(
            "正在提交 PR",
            body,
            None,
            s,
            ModalOpts { max_w: 384.0, dismissable: false, show_close: false, ..Default::default() },
            |_s: &mut AppState, _tx: &mut Tx| {},
        ));
    }

    // 7. PR created modal
    if let Some(pr_link) = &c.pr_link {
        let link = pr_link.clone();
        let view_pr_btn = primary_btn(
            &t("tools.community.viewPr"),
            Some(icon(&icons::ExternalLink, 16.0).color(pal.accent_fg)),
            s,
            false,
            move |s: &mut AppState, _tx: &mut Tx| {
                open_external_auto(&link);
                s.pages.tools.community.pr_link = None;
            },
        );
        let body = col()
            .w_full()
            .gap(12.0)
            .child(text(t("tools.community.prDesc")).font(ts(14.0, 400.0)).color(pal.text).wrap())
            .child(row().child(view_pr_btn));
        let footer = row()
            .child(neutral_btn(&t("tools.community.close"), s, false, |s: &mut AppState, _tx: &mut Tx| {
                s.pages.tools.community.pr_link = None;
            }));
        out.push(ui::modal(&t("tools.community.prCreated"), body, Some(footer), s, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.tools.community.pr_link = None;
        }));
    }

    out
}

fn ghost_btn_disabled(
    label: &str,
    s: &AppState,
    disabled: bool,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    solid_btn_ex(label, None, Color::TRANSPARENT, pal.text, pal.hover, None, 32.0, 12.0, 14.0, true, s, disabled, on_press)
}
