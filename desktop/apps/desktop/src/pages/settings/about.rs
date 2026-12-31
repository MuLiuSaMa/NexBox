//! 1:1 port of `AboutSettings` (`ThanksItemCard`) from `src/pages/SettingsPage.tsx`.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use rune::{col, el, icon, row, text, Color, Cx, El, Tx};

use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh};
use crate::widgets::{liquid_glass_card, GlassCardOpts};
use crate::icons;

use super::changelog;
use super::common as c;

#[derive(Clone, Debug)]
pub struct ThanksItem {
    pub name: String,
    pub url: String,
    pub logo: String,
}

pub struct AboutState {
    pub inited: bool,
    pub auto_update_enabled: bool,
    pub has_update: bool,
    pub is_checking: bool,
    pub is_downloading: bool,
    pub download_progress: f32,
    pub is_download_complete: bool,
    pub downloaded_file_path: String,
    pub latest_release: Option<serde_json::Value>,
    pub thanks_items: Vec<ThanksItem>,
    pub thanks_loading: bool,
    pub qq_first_icon_url: String,
    pub icon_paths: HashMap<String, String>,
    pub icon_requested: HashSet<String>,
    pub listener_ids: Vec<u64>,
    pub pending_tray_check: bool,
    pub changelog: changelog::ChangelogState,
}

impl Default for AboutState {
    fn default() -> Self {
        Self {
            inited: false,
            auto_update_enabled: true,
            has_update: false,
            is_checking: false,
            is_downloading: false,
            download_progress: 0.0,
            is_download_complete: false,
            downloaded_file_path: String::new(),
            latest_release: None,
            thanks_items: Vec::new(),
            thanks_loading: true,
            qq_first_icon_url: String::new(),
            icon_paths: HashMap::new(),
            icon_requested: HashSet::new(),
            listener_ids: Vec::new(),
            pending_tray_check: false,
            changelog: Default::default(),
        }
    }
}

fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) NexBox")
        .timeout(Duration::from_secs(15))
        .build()
        .unwrap_or_default()
}

async fn fetch_latest_release() -> Option<serde_json::Value> {
    let url = "https://api.gitcode.com/api/v5/repos/MuLiuSaMa/nexbox/releases/latest";
    let resp = http_client()
        .get(url)
        .header("Content-Type", "application/json")
        .header("Authorization", "Bearer WmAt3-nHJiYGKrCby8bGajtw")
        .send()
        .await
        .ok()?;
    if !resp.status().is_success() {
        return None;
    }
    let mut data = resp.json::<serde_json::Value>().await.ok()?;
    let tag = data.get("tag_name").and_then(|x| x.as_str()).unwrap_or("").to_string();
    if let Some(obj) = data.as_object_mut() {
        obj.insert("html_url".to_string(), serde_json::json!(format!("https://gitcode.com/MuLiuSaMa/nexbox/releases/tag/{tag}")));
    }
    Some(data)
}

fn start_download_flow(release: serde_json::Value, open_modal_on_start: bool, manual: bool) {
    c::push_inbox("settings.about.dl_begin", serde_json::json!({
        "release": release,
        "open_modal": open_modal_on_start,
    }));

    c::spawn_bg(async move {
        let _ = crate::api::call("reset_download_cancel", serde_json::json!({})).await;

        let assets = release.get("assets").and_then(|a| a.as_array()).cloned().unwrap_or_default();
        let asset = assets.into_iter().find(|a| {
            a.get("name").and_then(|n| n.as_str()).map(|n| n.ends_with(".msi") || n.ends_with(".exe")).unwrap_or(false)
        });

        let Some(asset) = asset else {
            let html = release.get("html_url").and_then(|x| x.as_str()).unwrap_or("").to_string();
            if !html.is_empty() {
                crate::api::call_bg("open_system_browser", serde_json::json!({ "url": html }));
            }
            return ("settings.about.dl_no_asset".to_string(), serde_json::Value::Null);
        };

        let name = asset.get("name").and_then(|x| x.as_str()).unwrap_or("update.msi").to_string();
        let raw_url = asset.get("browser_download_url").and_then(|x| x.as_str()).unwrap_or("").to_string();
        let download_url = raw_url.replace("https://test.gitcode.net/", "https://gitcode.com/");

        let res = crate::api::call("download_update", serde_json::json!({
            "url": download_url,
            "fileName": name,
            "silent": !manual,
        })).await;

        match res {
            Ok(v) => {
                let file_path = v.as_str().unwrap_or("").to_string();
                tokio::time::sleep(Duration::from_millis(1000)).await;
                let auto_enabled = crate::api::read_setting::<bool>("nexbox_auto_update").unwrap_or(true);
                if auto_enabled && !file_path.is_empty() {
                    let _ = crate::api::call("mark_pending_install", serde_json::json!({ "filePath": file_path })).await;
                }
                ("settings.about.dl_done".to_string(), serde_json::json!({ "ok": true, "path": file_path }))
            }
            Err(e) => {
                ("settings.about.dl_done".to_string(), serde_json::json!({ "ok": false, "err": e }))
            }
        }
    });
}

fn request_check_update(s: &mut AppState) {
    let a = &s.pages.settings.about;
    if c::is_store_build() {
        return;
    }
    if a.is_downloading || a.is_download_complete {
        s.global_modal = Some("update".to_string());
        return;
    }
    if a.is_checking {
        return;
    }
    s.pages.settings.about.is_checking = true;

    c::spawn_bg(async {
        let rel = fetch_latest_release().await;
        ("settings.about.check_result".to_string(), match rel {
            Some(r) => serde_json::json!({ "ok": true, "release": r }),
            None => serde_json::json!({ "ok": false }),
        })
    });
}

fn run_tray_check(s: &mut AppState) {
    let auto_update = crate::api::read_setting::<bool>("nexbox_auto_update").unwrap_or(true);
    s.pages.settings.about.auto_update_enabled = auto_update;
    if c::is_store_build() {
        return;
    }
    if !auto_update {
        let title = c::t("settings.generalSettings.autoUpdate");
        let hint = c::tr("settings.aboutSettings.autoUpdateDisabledHint", "已关闭，请开启后自动更新");
        s.toast("info", format!("{title} · {hint}"));
        return;
    }
    if s.pages.settings.about.is_downloading {
        s.global_modal = Some("update".to_string());
        return;
    }
    s.pages.settings.about.is_checking = true;
    c::spawn_bg(async {
        let rel = fetch_latest_release().await;
        ("settings.about.tray_check_result".to_string(), match rel {
            Some(r) => serde_json::json!({ "ok": true, "release": r }),
            None => serde_json::json!({ "ok": false }),
        })
    });
}

fn sync_update_info(s: &mut AppState) {
    let a = &s.pages.settings.about;
    let mut base = a.latest_release.clone().unwrap_or_else(|| serde_json::json!({}));
    if let Some(obj) = base.as_object_mut() {
        obj.insert("has_update".to_string(), serde_json::json!(a.has_update));
        obj.insert("is_downloading".to_string(), serde_json::json!(a.is_downloading));
        obj.insert("is_download_complete".to_string(), serde_json::json!(a.is_download_complete));
        obj.insert("progress".to_string(), serde_json::json!(a.download_progress));
        obj.insert("downloadProgress".to_string(), serde_json::json!(a.download_progress));
        obj.insert("downloaded_file_path".to_string(), serde_json::json!(a.downloaded_file_path));
        obj.insert("downloadedFilePath".to_string(), serde_json::json!(a.downloaded_file_path));
        obj.insert("auto_update_enabled".to_string(), serde_json::json!(a.auto_update_enabled));
    }
    s.update_info = base;
}

fn queue_missing_icons(s: &mut AppState) {
    let mut to_fetch: Vec<String> = Vec::new();
    {
        let st = &mut s.pages.settings.about;
        if !st.qq_first_icon_url.is_empty() && st.icon_requested.insert(st.qq_first_icon_url.clone()) {
            to_fetch.push(st.qq_first_icon_url.clone());
        }
        let logos: Vec<String> = st.thanks_items.iter().map(|t| t.logo.clone()).filter(|l| !l.is_empty()).collect();
        for l in logos {
            if st.icon_requested.insert(l.clone()) {
                to_fetch.push(l);
            }
        }
    }
    if to_fetch.is_empty() {
        return;
    }
    c::spawn_bg(async move {
        for url in to_fetch {
            let res = crate::api::call("get_qq_group_icon", serde_json::json!({ "url": url })).await;
            let path = res.ok().and_then(|v| v.as_str().map(|s| s.to_string())).unwrap_or_default();
            c::push_inbox("settings.about.icon_path_one", serde_json::json!({ "url": url, "path": path }));
        }
        ("settings.about.icons_batch_done".to_string(), serde_json::Value::Null)
    });
}

fn local_file_img(path: &str, size_pt: f32, w: f32, h: f32, fit: rune::SurfaceFit) -> El {
    if let Some(cache) = crate::images::ImgCache::global() {
        if let Some(px) = cache.file(path, size_pt) {
            return el().size(w, h).pixels_fit(&px, fit);
        }
    }
    el().size(w, h)
}

fn chevron_dark_aware(dark: bool) -> El {
    text("›").font(ts_lh(20.0, 400.0, 20.0)).color(if dark { hex(0x6B7280) } else { hex(0xA0AEC0) })
}

pub(crate) fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let a = &s.pages.settings.about;
    let store_build = c::is_store_build();
    let title_c = c::title_color(&pal);
    let label_c = c::label_color(&pal);
    let sub_c = c::sub_label_color(&pal);
    let icon_fg = if pal.dark { Color::WHITE } else { hex(0x1A202C) };

    if a.is_checking {
        c::keep_spinning(cx);
    }

    let mut root = col().w_full().min_w(0.0);
    root = root.child(c::page_title(&c::t("settings.aboutSettings.title"), &pal));

    // ── Logo banner (team Logo | 竖线 | 新境盒 Logo, click once opens nexbox.cn) ──
    {
        let team_logo = c::embedded_img(
            "logo:team",
            include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/logo/team.webp")),
            48.0,
            168.0,
            24.0,
            rune::SurfaceFit::Fit,
        );
        let graphic_logo = if pal.dark {
            c::embedded_img("logo:nbw", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/logo/NBW.webp")), 64.0, 44.0, 44.0, rune::SurfaceFit::Fit)
        } else {
            c::embedded_img("logo:nbb", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/logo/NBB.webp")), 64.0, 44.0, 44.0, rune::SurfaceFit::Fit)
        };
        let text_logo = if pal.dark {
            c::embedded_img("logo:cnbw", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/logo/CNBW.webp")), 64.0, 102.0, 34.0, rune::SurfaceFit::Fit)
        } else {
            c::embedded_img("logo:cnbb", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/logo/CNBB.webp")), 64.0, 102.0, 34.0, rune::SurfaceFit::Fit)
        };

        let banner_inner = row().w_full().items_center().justify_center().gap(16.0)
            .child(team_logo)
            .child(el().w(1.0).h(20.0).fill(if pal.dark { rgba(255, 255, 255, 0.22) } else { hex(0xCBD5E0) }).shrink())
            .child(
                row().items_center().gap(6.0)
                    .child(graphic_logo.ml(-8.0))
                    .child(text_logo),
            );

        let banner_card = liquid_glass_card(col().w_full().padding(20.0).child(banner_inner), s, GlassCardOpts::default())
            .mb(16.0)
            .on_press(|_s: &mut AppState, _tx: &mut Tx| c::open_url("https://nexbox.cn"));
        root = root.child(banner_card);
    }

    // ── 第一行：开源仓库 + 版本号 + 问题反馈 ──
    {
        let mut row1 = row().w_full().flex_wrap().items_stretch().gap(16.0).mb(16.0);

        if !store_build {
            let icon_box = row().size(42.0, 42.0).radius(16.0).continuous_corners().center().shrink()
                .child(icon(&icons::LuGithub, 22.0).color(icon_fg));
            let texts = col().grow(1.0).min_w(0.0).gap(4.0)
                .child(text(c::t("settings.aboutSettings.repo")).font(ts(16.0, 700.0)).color(label_c).truncate())
                .child(text(c::t("settings.aboutSettings.repoSubtitle")).font(ts(14.0, 400.0)).color(sub_c).truncate());
            let gh_bg = if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() };
            let gh_hover = if s.glass_on { rgba(128, 128, 128, 0.18) } else { pal.solid_btn_hover() };
            let gh_btn = row()
                .size(30.0, 30.0)
                .radius(12.0).continuous_corners()
                .center()
                .fill(gh_bg)
                .hover(gh_hover)
                .help("GitHub")
                .shrink()
                .on_press(|_s: &mut AppState, _tx: &mut Tx| c::open_url("https://github.com/MuLiuSaMa/NexBox"))
                .child(icon(&icons::RiGithubFill, 20.0).color(icon_fg));

            let body = row().w_full().padding(20.0).items_center().gap(16.0)
                .child(icon_box).child(texts).child(gh_btn);
            let card = liquid_glass_card(body, s, GlassCardOpts::default())
                .grow(1.0)
                .min_w(200.0)
                .on_press(|_s: &mut AppState, _tx: &mut Tx| c::open_url("https://github.com/MuLiuSaMa/NexBox"));
            row1 = row1.child(card);
        }

        // Version card
        let ver_ic: El = if store_build {
            icon(&icons::LuInfo, 22.0).color(icon_fg)
        } else if a.is_checking {
            icon(&icons::LuRefreshCw, 22.0).color(icon_fg).icon_rotation(c::spin_angle())
        } else if a.has_update {
            icon(&icons::LuDownload, 22.0).color(icon_fg)
        } else {
            icon(&icons::Package, 22.0).color(icon_fg)
        };
        let subtitle = if store_build {
            c::t("settings.aboutSettings.storeVersion")
        } else if a.is_checking {
            format!("{}...", c::t("settings.aboutSettings.check"))
        } else if a.has_update {
            c::t("settings.aboutSettings.newVersion")
        } else {
            c::t("settings.aboutSettings.noUpdate")
        };

        let main_row = row().w_full().items_center().gap(16.0)
            .child(row().size(42.0, 42.0).radius(16.0).continuous_corners().center().shrink().child(ver_ic))
            .child(
                col().grow(1.0).min_w(0.0).gap(4.0)
                    .child(text(format!("v{}", env!("CARGO_PKG_VERSION"))).font(ts(16.0, 700.0)).color(label_c).truncate())
                    .child(text(subtitle).font(ts(14.0, 400.0)).color(sub_c).truncate()),
            );
        let main_row = if !store_build { main_row.child(chevron_dark_aware(pal.dark)) } else { main_row };

        let mut ver_body = col().w_full().padding(20.0).gap(12.0).child(main_row);
        if !store_build && ((a.is_downloading && !a.is_download_complete) || a.is_download_complete) {
            let dl_btn = if a.is_downloading && !a.is_download_complete {
                let p_txt = (a.download_progress.round() as i32).to_string();
                c::lg_btn(
                    &c::trf("settings.aboutSettings.downloadingWithProgress", "下载中 {{progress}}%", &[("progress", &p_txt)]),
                    Some(icon(&icons::LuDownload, 12.0).color(c::contrast_color_for(s.accent))),
                    "xs", 16.0, false, false, s,
                    |s: &mut AppState, _tx: &mut Tx| { s.global_modal = Some("update".to_string()); },
                ).w_full()
            } else {
                c::lg_btn(
                    &c::t("settings.aboutSettings.pendingInstall"),
                    Some(icon(&icons::LuRefreshCw, 12.0).color(c::contrast_color_for(s.accent))),
                    "xs", 16.0, false, false, s,
                    |s: &mut AppState, _tx: &mut Tx| { s.global_modal = Some("update".to_string()); },
                ).w_full()
            };
            ver_body = ver_body.child(row().w_full().child(dl_btn));
        }

        let mut ver_card = liquid_glass_card(ver_body, s, GlassCardOpts::default()).grow(1.0).min_w(200.0);
        if !store_build {
            ver_card = ver_card.on_press(|s: &mut AppState, _tx: &mut Tx| {
                if s.pages.settings.about.is_downloading || s.pages.settings.about.is_download_complete {
                    return;
                }
                if s.pages.settings.about.has_update {
                    s.global_modal = Some("update".to_string());
                } else {
                    request_check_update(s);
                }
            });
        }
        row1 = row1.child(ver_card);

        // Feedback card
        let fb_body = row().w_full().padding(20.0).items_center().gap(16.0)
            .child(row().size(42.0, 42.0).radius(16.0).continuous_corners().center().shrink().child(icon(&icons::LuBug, 20.0).color(icon_fg)))
            .child(
                col().grow(1.0).min_w(0.0).gap(4.0)
                    .child(text(c::t("settings.aboutSettings.feedbackTitle")).font(ts(16.0, 700.0)).color(label_c).truncate())
                    .child(text("nexbox.cn/feedback").font(ts(14.0, 400.0)).color(sub_c).truncate()),
            )
            .child(chevron_dark_aware(pal.dark));
        let fb_card = liquid_glass_card(fb_body, s, GlassCardOpts::default())
            .grow(1.0)
            .min_w(200.0)
            .on_press(|_s: &mut AppState, _tx: &mut Tx| c::open_url("https://nexbox.cn/feedback"));
        row1 = row1.child(fb_card);

        root = root.child(row1);
    }

    // ── 第二行：作者 木流 + 官方QQ群 ──
    {
        let mut row2 = row().w_full().flex_wrap().items_stretch().gap(16.0).mb(16.0);

        let avatar = el()
            .size(42.0, 42.0)
            .radius(16.0)
            .clip_rounded(16.0)
            .shrink()
            .child(c::embedded_img(
                "logo:muliu",
                include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/logo/MuLiuSaMa.webp")),
                48.0, 42.0, 42.0,
                rune::SurfaceFit::Fill,
            ));
        let author_texts = col().grow(1.0).min_w(0.0).gap(4.0)
            .child(text("木流").font(ts(16.0, 700.0)).color(label_c))
            .child(text(c::t("settings.aboutSettings.author")).font(ts(14.0, 400.0)).color(sub_c));

        let mut author_row = row().w_full().padding(20.0).items_center().gap(16.0).child(avatar).child(author_texts);
        if !store_build {
            let icon_btn_bg = if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() };
            let neutral_hover = if s.glass_on { rgba(128, 128, 128, 0.18) } else { pal.solid_btn_hover() };
            let bili_hover = if s.glass_on { rgba(0, 161, 214, 0.1) } else { pal.solidify_btn_hover(icon_btn_bg, rgba(0, 161, 214, 0.1)) };
            let icons_row = row().items_center().gap(8.0).shrink()
                .child(
                    row().size(30.0, 30.0).radius(12.0).continuous_corners().center().fill(icon_btn_bg).hover(neutral_hover)
                        .help("小黑盒")
                        .on_press(|_s: &mut AppState, _tx: &mut Tx| c::open_url("https://xiaoheihe.cn/app/user/profile/56380800"))
                        .child(c::embedded_img("icon:xiaoheihe", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/icons/xiaoheihe.webp")), 24.0, 22.0, 22.0, rune::SurfaceFit::Fit)),
                )
                .child(
                    row().size(30.0, 30.0).radius(12.0).continuous_corners().center().fill(icon_btn_bg).hover(bili_hover)
                        .help("Bilibili")
                        .on_press(|_s: &mut AppState, _tx: &mut Tx| c::open_url("https://space.bilibili.com/1614951812"))
                        .child(icon(&icons::RiBilibiliFill, 20.0).color(hex(0x00A1D6))),
                )
                .child(
                    row().size(30.0, 30.0).radius(12.0).continuous_corners().center().fill(icon_btn_bg).hover(neutral_hover)
                        .help("抖音")
                        .on_press(|_s: &mut AppState, _tx: &mut Tx| c::open_url("https://www.douyin.com/user/MS4wLjABAAAAytD1zP6zVeXgPQuG-PWHq4AhsZz9zNXPcJap2JVaoG88Ani9tmBj0FtH7DLrQWsH"))
                        .child(icon(&icons::RiTiktokFill, 18.0).color(hex(0x000000))),
                );
            author_row = author_row.child(icons_row);
        }
        let author_card = liquid_glass_card(author_row, s, GlassCardOpts::default()).grow(1.0).min_w(200.0);
        row2 = row2.child(author_card);

        // QQ group card
        let qq_icon_el: El = if a.qq_first_icon_url.is_empty() {
            c::embedded_img("icon:qq-default", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/icons/qq.webp")), 48.0, 42.0, 42.0, rune::SurfaceFit::Fill)
        } else if let Some(local_path) = a.icon_paths.get(&a.qq_first_icon_url) {
            if local_path.is_empty() {
                c::embedded_img("icon:qq-default", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/icons/qq.webp")), 48.0, 42.0, 42.0, rune::SurfaceFit::Fill)
            } else {
                local_file_img(local_path, 42.0, 42.0, 42.0, rune::SurfaceFit::Fill)
            }
        } else {
            row().size(42.0, 42.0).center().child(c::loading_spinner(18.0, hex(0x12B7F5)))
        };

        let qq_body = row().w_full().padding(20.0).items_center().gap(16.0)
            .child(row().size(42.0, 42.0).radius(16.0).continuous_corners().clip_rounded(16.0).center().shrink().child(qq_icon_el))
            .child(
                col().grow(1.0).min_w(0.0).gap(4.0)
                    .child(text(c::t("settings.aboutSettings.qqGroup")).font(ts(16.0, 700.0)).color(label_c).truncate())
                    .child(text(c::t("settings.aboutSettings.qqGroupSubtitle")).font(ts(14.0, 400.0)).color(sub_c).truncate()),
            )
            .child(chevron_dark_aware(pal.dark));

        let qq_card = liquid_glass_card(qq_body, s, GlassCardOpts::default())
            .grow(1.0)
            .min_w(200.0)
            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                s.global_modal = Some("qq-group".to_string());
            });
        row2 = row2.child(qq_card);

        root = root.child(row2);
    }

    if a.qq_first_icon_url.is_empty() || (a.qq_first_icon_url.len() > 0 && !a.icon_paths.contains_key(&a.qq_first_icon_url)) {
        c::keep_spinning(cx);
    }

    // ── 所有版本更新日志 ──
    {
        let body = row().w_full().padding(20.0).items_center().gap(16.0)
            .child(row().size(42.0, 42.0).radius(16.0).continuous_corners().center().shrink().child(icon(&icons::LuHistory, 20.0).color(icon_fg)))
            .child(
                col().grow(1.0).min_w(0.0).gap(4.0)
                    .child(text(c::t("settings.aboutSettings.allChangelogTitle")).font(ts(16.0, 700.0)).color(label_c).truncate())
                    .child(text(c::t("settings.aboutSettings.allChangelogSubtitle")).font(ts(14.0, 400.0)).color(sub_c).truncate()),
            )
            .child(chevron_dark_aware(pal.dark));

        root = root.child(
            liquid_glass_card(body, s, GlassCardOpts::default())
                .mb(24.0)
                .on_press(|s: &mut AppState, _tx: &mut Tx| {
                    s.pages.settings.about.changelog.is_open = true;
                }),
        );
    }

    // ── 特别鸣谢 ──
    if !store_build {
        let mut thanks_block = col().w_full()
            .child(text(c::t("settings.aboutSettings.specialThanks.title")).font(ts(18.0, 700.0)).color(title_c).mb(16.0));
        if a.thanks_loading {
            thanks_block = thanks_block.child(c::padding_center_msg(&c::t("settings.sponsorSettings.sponsorList.loading"), sub_c));
        } else {
            let mut wrap = row().w_full().flex_wrap().justify_center().gap(16.0);
            for (idx, item) in a.thanks_items.iter().enumerate() {
                let ic_box = el().size(34.0, 34.0).radius(16.0).clip_rounded(16.0).center().shrink();
                let ic_box = if !item.logo.is_empty() {
                    if let Some(p) = a.icon_paths.get(&item.logo).filter(|p| !p.is_empty()) {
                        ic_box.child(local_file_img(p, 34.0, 34.0, 34.0, rune::SurfaceFit::Fit))
                    } else {
                        ic_box
                    }
                } else {
                    ic_box
                };
                let url = item.url.clone();
                let card_inner = row().w_full().items_center().gap(12.0)
                    .child(ic_box)
                    .child(text(item.name.clone()).font(ts(14.0, 700.0)).color(label_c).grow(1.0).min_w(0.0).truncate())
                    .child(text("›").font(ts_lh(18.0, 400.0, 18.0)).color(if pal.dark { hex(0x6B7280) } else { hex(0xA0AEC0) }));
                let card = liquid_glass_card(
                    row().w(200.0).padding(12.0).child(card_inner),
                    s,
                    GlassCardOpts::default(),
                )
                .key(format!("thanks-card-{idx}"))
                .on_press(move |_s: &mut AppState, _tx: &mut Tx| {
                    if !url.is_empty() {
                        c::open_url(&url);
                    }
                });
                wrap = wrap.child(card);
            }
            thanks_block = thanks_block.child(wrap);
        }
        root = root.child(thanks_block);
    }

    root
}

pub(crate) fn poll(s: &mut AppState, _now: f64, tx: &mut Tx) -> bool {
    if !s.pages.settings.about.inited && s.pages.settings.active_section != "about" {
        return false;
    }
    let mut changed = false;
    if !s.pages.settings.about.inited {
        s.pages.settings.about.inited = true;
        s.pages.settings.about.auto_update_enabled = crate::api::read_setting::<bool>("nexbox_auto_update").unwrap_or(true);
        s.pages.settings.about.thanks_loading = true;

        if !c::is_store_build() {
            crate::api::spawn_call("settings.thanks", "get_thanks", serde_json::json!({}));
        } else {
            s.pages.settings.about.thanks_loading = false;
        }
        crate::api::spawn_call("settings.qq_groups", "get_qq_groups", serde_json::json!({}));

        // Listen to download-progress events (matches update-context.tsx).
        let lid = s.listen("download-progress", |s: &mut AppState, p: &serde_json::Value| {
            if let Some(prog) = p.get("progress").and_then(|v| v.as_f64()) {
                s.pages.settings.about.download_progress = prog as f32;
                if prog < 100.0 {
                    s.pages.settings.about.is_downloading = true;
                }
            }
        });
        s.pages.settings.about.listener_ids.push(lid);
        let lid = s.listen("update-download-finished", |s: &mut AppState, p: &serde_json::Value| {
            let ok = p.get("ok").and_then(|v| v.as_bool()).unwrap_or(false);
            let cancelled = p.get("cancelled").and_then(|v| v.as_bool()).unwrap_or(false);
            let path = if ok {
                p.get("path").and_then(|v| v.as_str()).filter(|path| !path.is_empty())
            } else {
                None
            };
            {
                let st = &mut s.pages.settings.about;
                st.is_downloading = false;
                if let Some(path) = path {
                    st.is_download_complete = true;
                    st.download_progress = 100.0;
                    st.downloaded_file_path = path.to_string();
                } else {
                    st.is_download_complete = false;
                    if cancelled {
                        st.download_progress = 0.0;
                    }
                }
            }
            sync_update_info(s);
        });
        s.pages.settings.about.listener_ids.push(lid);
        changed = true;
    }

    if let Some(res) = s.take_query("settings.thanks") {
        s.pages.settings.about.thanks_loading = false;
        if let Ok(v) = res {
            if let Some(arr) = v.as_array() {
                s.pages.settings.about.thanks_items = arr.iter().filter_map(|item| {
                    Some(ThanksItem {
                        name: item.get("name")?.as_str()?.to_string(),
                        url: item.get("url").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                        logo: item.get("logo").and_then(|x| x.as_str()).unwrap_or("").to_string(),
                    })
                }).collect();
            }
        }
        queue_missing_icons(s);
        changed = true;
    }

    if let Some(res) = s.take_query("settings.qq_groups") {
        if let Ok(v) = res {
            if let Some(first) = v.as_array().and_then(|a| a.first()) {
                let icon_url = first.get("icon").and_then(|x| x.as_str()).unwrap_or("").to_string();
                s.pages.settings.about.qq_first_icon_url = icon_url;
            }
        }
        queue_missing_icons(s);
        changed = true;
    }

    if s.pages.settings.about.pending_tray_check {
        s.pages.settings.about.pending_tray_check = false;
        run_tray_check(s);
        changed = true;
    }

    for (tag, v) in c::drain_inbox_prefix("settings.about.") {
        match tag.as_str() {
            "settings.about.icon_path_one" => {
                let url = v.get("url").and_then(|x| x.as_str()).unwrap_or("").to_string();
                let path = v.get("path").and_then(|x| x.as_str()).unwrap_or("").to_string();
                if !url.is_empty() {
                    s.pages.settings.about.icon_paths.insert(url, path);
                    changed = true;
                }
            }
            "settings.about.check_result" => {
                s.pages.settings.about.is_checking = false;
                let ok = v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false);
                let current = env!("CARGO_PKG_VERSION");
                if ok {
                    if let Some(rel) = v.get("release") {
                        let tag_name = rel.get("tag_name").and_then(|x| x.as_str()).unwrap_or("").to_string();
                        if changelog::compare_versions_newer(current, &tag_name) {
                            s.pages.settings.about.latest_release = Some(rel.clone());
                            s.pages.settings.about.has_update = true;
                            let auto_upd = s.pages.settings.about.auto_update_enabled;
                            if auto_upd {
                                s.global_modal = Some("update".to_string());
                                start_download_flow(rel.clone(), true, false);
                            } else {
                                s.global_modal = Some("update".to_string());
                            }
                        } else {
                            s.toast("success", c::t("settings.aboutSettings.noUpdate"));
                        }
                    }
                } else {
                    s.toast("error", c::t("settings.aboutSettings.checkFailed"));
                }
                sync_update_info(s);
                changed = true;
            }
            "settings.about.tray_check_result" => {
                s.pages.settings.about.is_checking = false;
                let ok = v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false);
                if ok {
                    if let Some(rel) = v.get("release") {
                        let tag_name = rel.get("tag_name").and_then(|x| x.as_str()).unwrap_or("").to_string();
                        if changelog::compare_versions_newer(env!("CARGO_PKG_VERSION"), &tag_name) {
                            s.pages.settings.about.latest_release = Some(rel.clone());
                            s.pages.settings.about.has_update = true;
                            s.global_modal = Some("update".to_string());
                            start_download_flow(rel.clone(), false, false);
                        } else {
                            s.toast("success", c::t("settings.aboutSettings.noUpdate"));
                        }
                    }
                } else {
                    s.toast("error", c::t("settings.aboutSettings.checkFailed"));
                }
                sync_update_info(s);
                changed = true;
            }
            "settings.about.dl_begin" => {
                let open_modal = v.get("open_modal").and_then(|x| x.as_bool()).unwrap_or(false);
                s.pages.settings.about.is_downloading = true;
                s.pages.settings.about.is_download_complete = false;
                s.pages.settings.about.download_progress = 0.0;
                s.pages.settings.about.has_update = true;
                if let Some(rel) = v.get("release") {
                    s.pages.settings.about.latest_release = Some(rel.clone());
                }
                if open_modal {
                    s.global_modal = Some("update".to_string());
                }
                sync_update_info(s);
                changed = true;
            }
            "settings.about.dl_done" => {
                let ok = v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false);
                s.pages.settings.about.is_downloading = false;
                if ok {
                    s.pages.settings.about.is_download_complete = true;
                    s.pages.settings.about.download_progress = 100.0;
                    s.pages.settings.about.downloaded_file_path = v.get("path").and_then(|x| x.as_str()).unwrap_or("").to_string();
                } else {
                    s.pages.settings.about.is_download_complete = false;
                    let auto_upd = s.pages.settings.about.auto_update_enabled;
                    if auto_upd {
                        s.toast("error", c::t("settings.aboutSettings.downloadFailed"));
                    }
                }
                sync_update_info(s);
                changed = true;
            }
            "settings.about.dl_no_asset" => {
                s.pages.settings.about.is_downloading = false;
                sync_update_info(s);
                changed = true;
            }
            _ => {}
        }
    }

    if s.pages.settings.about.is_checking {
        tx.wake_at_unix(c::unix_ms_now() + 50);
        changed = true;
    }

    changed
}
