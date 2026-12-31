//! 1:1 port of `src/components/df/StreamerProfileCard.tsx`.

use rune::{col, el, icon, row, text, Color, El, SurfaceFit, Tx};
use serde_json::json;

use crate::icons;
use crate::i18n::{t, tf};
use crate::state::AppState;
use crate::theme::{hex, ts, ts_lh, R_LG};

use super::streamer_data::{streamer_image_px, Equipment, StreamerEntry};
use super::surface::surface;

pub const TAG_OPEN_EXTERNAL: &str = "delta-force.open-external-link";

pub fn handle_card_queries(s: &mut AppState) -> bool {
    if let Some(res) = s.take_query(TAG_OPEN_EXTERNAL) {
        if res.is_err() {
            let msg = t("deltaForce.openFailed");
            s.toast("error", msg);
        }
        return true;
    }
    false
}

fn equipment_of(entry: &StreamerEntry) -> &[Equipment] {
    entry
        .profile
        .as_ref()
        .and_then(|p| p.equipment.as_ref())
        .map(|v| v.as_slice())
        .unwrap_or(&[])
}

pub fn equip_page_count(entry: &StreamerEntry) -> usize {
    let rest_len = equipment_of(entry).len().saturating_sub(1);
    ((rest_len + 3) / 4).max(1)
}

fn platform_mark(platform: &str, s: &AppState) -> El {
    let _ = s;
    let inner: El = if platform.contains("抖音") {
        match crate::images::ImgCache::global().and_then(|c| {
            let bytes: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/icons/douyin.webp"));
            c.bytes("public-icon-douyin", &bytes[..], 13.0)
        }) {
            Some(px) => el().size(13.0, 13.0).pixels_fit(&px, SurfaceFit::Fit),
            None => el().size(13.0, 13.0),
        }
    } else {
        let first = platform.chars().next().map(|c| c.to_string()).unwrap_or_default();
        text(first).font(ts_lh(10.0, 700.0, 10.0)).color(Color::WHITE)
    };

    el()
        .size(22.0, 22.0)
        .radius(11.0).continuous_corners()
        .center()
        .fill(hex(0x000000))
        .border(2.0, Color::WHITE)
        .child(inner)
}

fn dpi_poll_row(dpi: Option<&str>, polling: Option<&str>, sub_color: Color, text_color: Color, label_prefix: &str) -> El {
    let dpi = dpi.unwrap_or("");
    let polling = polling.unwrap_or("");
    let mut r = row().flex_wrap().items_center().gap(12.0);
    if !dpi.is_empty() {
        r = r.child(
            row()
                .items_end()
                .child(text("DPI ").font(ts(12.0, 400.0)).color(sub_color))
                .child(text(dpi.to_string()).font(ts(12.0, 400.0)).color(text_color)),
        );
    }
    if !polling.is_empty() {
        r = r.child(
            row()
                .items_end()
                .child(text(format!("{label_prefix} ")).font(ts(12.0, 400.0)).color(sub_color))
                .child(text(polling.to_string()).font(ts(12.0, 400.0)).color(text_color)),
        );
    }
    r
}

fn equipment_tile(item: &Equipment, compact: bool, s: &AppState) -> El {
    let pal = s.pal();
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };
    let sub_color = if pal.dark { hex(0xA0A0A0) } else { hex(0x4A5568) };
    let tile_bg = if pal.dark { hex(0x181818) } else { hex(0xF7FAFC) };
    let border_color = if pal.dark { hex(0x2C2C2C) } else { hex(0xE2E8F0) };

    let img_h = if compact { 72.0 } else { 104.0 };
    let raw_img = item.image_url.as_deref().unwrap_or("");
    let img_box = if !raw_img.is_empty() {
        let mut b = col().w_full().h(img_h).items_center().justify_center();
        if let Some(px) = streamer_image_px(raw_img, img_h) {
            b = b.child(el().w_full().h(img_h).pixels_fit(&px, SurfaceFit::Fit));
        }
        b
    } else {
        col()
            .w_full()
            .h(img_h)
            .items_center()
            .justify_center()
            .child(icon(&icons::Gamepad2, 28.0).color(sub_color))
    };

    let model_text = text(item.model.clone())
        .font(ts_lh(14.0, 600.0, 14.0 * 1.3))
        .color(text_color)
        .wrap()
        .max_lines(2)
        .w_full();

    let mut body = col()
        .w_full()
        .items_stretch()
        .gap(8.0)
        .child(img_box)
        .child(
            col()
                .w_full()
                .items_stretch()
                .child(text(item.brand.clone()).font(ts(12.0, 400.0)).color(sub_color).truncate().w_full())
                .child(model_text),
        );

    let has_dpi = item.dpi.as_deref().map(|s| !s.is_empty()).unwrap_or(false);
    let has_poll = item.polling_rate.as_deref().map(|s| !s.is_empty()).unwrap_or(false);
    if has_dpi || has_poll {
        body = body.child(dpi_poll_row(
            item.dpi.as_deref(),
            item.polling_rate.as_deref(),
            sub_color,
            text_color,
            &t("streamerSettings.pollingRate"),
        ));
    }

    let mut tile = col()
        .w_full()
        .padding(12.0)
        .radius(R_LG)
        .continuous_corners()
        .fill(tile_bg)
        .border(1.0, border_color)
        .border_layout()
        .child(body);

    if let Some(url) = item.official_url.clone().filter(|u| !u.is_empty()) {
        tile = tile
            .hover_border(hex(0x98DDD0))
            .on_press(move |_: &mut AppState, _: &mut Tx| {
                crate::api::spawn_call(
                    TAG_OPEN_EXTERNAL,
                    "open_url_in_system_browser",
                    json!({ "url": url.clone() }),
                );
            });
    }

    tile
}

fn badge_pill_10(label: &str, bg: Color, fg: Color) -> El {
    row()
        .px(10.0)
        .py(2.0)
        .radius(999.0)
        .fill(bg)
        .items_center()
        .justify_center()
        .child(text(label.to_uppercase()).font(ts(10.0, 500.0)).color(fg))
}

pub fn streamer_profile_card(entry: &StreamerEntry, order: usize, page: usize, s: &AppState) -> El {
    let pal = s.pal();
    let primary_color = pal.accent;
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };
    let sub_color = if pal.dark { hex(0xA0A0A0) } else { hex(0x4A5568) };
    let label_color = if pal.dark { hex(0x8A8A8A) } else { hex(0x718096) };
    let border_color = if pal.dark { hex(0x2C2C2C) } else { hex(0xE2E8F0) };
    let avatar_bg = if pal.dark { hex(0x1F1F1F) } else { hex(0xEDF2F7) };
    let badge_bg = if pal.dark { hex(0x242424) } else { hex(0xEDF2F7) };
    let featured_bg = if pal.dark { hex(0x181818) } else { hex(0xF7FAFC) };

    let avatar_inner: El = match entry.avatar.as_deref().filter(|a| !a.is_empty()) {
        Some(av) => match streamer_image_px(av, 96.0) {
            Some(px) => el().size(90.0, 90.0).pixels_fit(&px, SurfaceFit::Fill),
            None => el().size(90.0, 90.0),
        },
        None => icon(&icons::Gamepad2, 36.0).color(primary_color),
    };

    let avatar_circle = el()
        .size(96.0, 96.0)
        .radius(48.0)
        .center()
        .fill(avatar_bg)
        .border(3.0, primary_color.alpha(0x66 as f32 / 255.0))
        .clip_rounded(48.0)
        .child(avatar_inner);

    let avatar_wrap = col()
        .size(96.0, 96.0)
        .child(avatar_circle)
        .child(platform_mark(&entry.platform, s).pin(None, None, Some(2.0), Some(2.0)));

    let mut tags_wrap = row().flex_wrap().justify_center().items_center().gap(8.0);
    tags_wrap = tags_wrap.child(badge_pill_10(&entry.platform, badge_bg, sub_color));
    if let Some(tags) = &entry.tags {
        for tag in tags {
            tags_wrap = tags_wrap.child(badge_pill_10(tag, badge_bg, sub_color));
        }
    }

    let mut profile_inner = col()
        .w_full()
        .items_stretch()
        .gap(16.0)
        .child(
            text(format!("{:02} / {}", order, t("streamerSettings.archive")))
                .font(ts(11.0, 400.0).tracking(11.0 * 0.08))
                .color(label_color),
        )
        .child(
            col()
                .w_full()
                .items_center()
                .gap(12.0)
                .child(avatar_wrap)
                .child(
                    col()
                        .w_full()
                        .items_center()
                        .gap(4.0)
                        .child(text(entry.name.clone()).font(ts_lh(24.0, 800.0, 24.0 * 1.2)).color(text_color))
                        .child(text(entry.game.clone()).font(ts(14.0, 400.0)).color(sub_color)),
                )
                .child(tags_wrap),
        );

    if let Some(updated) = entry
        .profile
        .as_ref()
        .and_then(|p| p.updated.as_deref())
        .filter(|u| !u.is_empty())
    {
        profile_inner = profile_inner.child(
            text(tf("streamerSettings.updatedAt", &[("date", updated)]))
                .font(ts(10.0, 400.0))
                .color(label_color)
                .align(rune::Align::Center)
                .w_full(),
        );
    }

    let profile_card = surface(profile_inner.padding(20.0), None, s);

    let equipment = equipment_of(entry);
    let mut root = col()
        .w_full()
        .items_stretch()
        .gap(16.0)
        .child(profile_card);

    if !equipment.is_empty() {
        let featured = &equipment[0];
        let rest: Vec<&Equipment> = equipment[1..].iter().collect();
        let page_count = ((rest.len() + 3) / 4).max(1);
        let cur_page = page.min(page_count.saturating_sub(1));
        let start = cur_page * 4;
        let page_items: Vec<&Equipment> = rest.iter().skip(start).take(4).copied().collect();

        let featured_img: El = match featured.image_url.as_deref().filter(|u| !u.is_empty()) {
            Some(u) => match streamer_image_px(u, 72.0) {
                Some(px) => el().size(72.0, 72.0).pixels_fit(&px, SurfaceFit::Fit),
                None => el().size(72.0, 72.0),
            },
            None => el().size(72.0, 72.0),
        };

        let mut featured_right = col()
            .grow(1.0)
            .min_w(0.0)
            .items_stretch()
            .child(text(featured.brand.clone()).font(ts(12.0, 400.0)).color(sub_color))
            .child(
                text(featured.model.clone())
                    .font(ts(14.0, 700.0))
                    .color(text_color)
                    .wrap()
                    .max_lines(2)
                    .w_full(),
            );
        let f_has_dpi = featured.dpi.as_deref().map(|x| !x.is_empty()).unwrap_or(false);
        let f_has_poll = featured.polling_rate.as_deref().map(|x| !x.is_empty()).unwrap_or(false);
        if f_has_dpi || f_has_poll {
            featured_right = featured_right.child(dpi_poll_row(
                featured.dpi.as_deref(),
                featured.polling_rate.as_deref(),
                sub_color,
                text_color,
                &t("streamerSettings.pollingRate"),
            ).mt(4.0));
        }

        let featured_box = col()
            .w_full()
            .padding(12.0)
            .radius(R_LG)
            .continuous_corners()
            .fill(featured_bg)
            .border(1.0, border_color)
            .border_layout()
            .child(
                row()
                    .w_full()
                    .items_center()
                    .gap(12.0)
                    .child(
                        col()
                            .size(72.0, 72.0)
                            .items_center()
                            .justify_center()
                            .child(featured_img),
                    )
                    .child(featured_right),
            );

        let mut gear_col = col()
            .w_full()
            .items_stretch()
            .gap(12.0)
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .child(
                        text(t("streamerSettings.gear"))
                            .font(ts(12.0, 400.0).tracking(12.0 * 0.05))
                            .color(label_color),
                    )
                    .child(
                        text(format!("{} {}", equipment.len(), t("streamerSettings.items")))
                            .font(ts(10.0, 400.0))
                            .color(label_color),
                    ),
            )
            .child(featured_box);

        if !rest.is_empty() {
            let mut grid = col().w_full().equal_columns(2).gap(8.0);
            for item in page_items {
                grid = grid.child(equipment_tile(item, true, s));
            }
            gear_col = gear_col.child(grid);
        }

        if page_count > 1 {
            gear_col = gear_col.child(
                row()
                    .w_full()
                    .justify_center()
                    .items_center()
                    .gap(8.0)
                    .child(
                        {
                            let mut b = row()
                                .size(24.0, 24.0)
                                .radius(R_LG)
                                .center()
                                .opacity(if cur_page == 0 { 0.4 } else { 1.0 });
                            if !s.glass_on {
                                b = b.fill(pal.solid_btn_bg()).hover(pal.solid_btn_hover());
                            }
                            b.on_press(move |s: &mut AppState, _: &mut Tx| {
                                if cur_page > 0 {
                                    s.pages.streamer_profile.equip_page = cur_page - 1;
                                }
                            })
                            .child(icon(&icons::ChevronLeft, 15.0).color(sub_color))
                        },
                    )
                    .child(
                        text(format!("{} / {}", cur_page + 1, page_count))
                            .font(ts(12.0, 400.0))
                            .color(sub_color),
                    )
                    .child(
                        {
                            let mut b = row()
                                .size(24.0, 24.0)
                                .radius(R_LG)
                                .center()
                                .opacity(if cur_page >= page_count - 1 { 0.4 } else { 1.0 });
                            if !s.glass_on {
                                b = b.fill(pal.solid_btn_bg()).hover(pal.solid_btn_hover());
                            }
                            b.on_press(move |s: &mut AppState, _: &mut Tx| {
                                if cur_page + 1 < page_count {
                                    s.pages.streamer_profile.equip_page = cur_page + 1;
                                }
                            })
                            .child(icon(&icons::ChevronRight, 15.0).color(sub_color))
                        },
                    ),
            );
        }

        root = root.child(surface(gear_col.padding(16.0), None, s));
    }

    root
}
