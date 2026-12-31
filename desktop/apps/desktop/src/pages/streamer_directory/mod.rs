//! 1:1 Rune port of `src/pages/StreamerDirectoryPage.tsx`.

use rune::{col, el, icon, row, text, Align, Color, Cx, El, SurfaceFit, Tx};

use crate::icons;
use crate::i18n::{t, tf};
use crate::state::AppState;
use crate::theme::{hex, ts, ts_lh, R_SM};
use crate::widgets::page_header_mb;

use crate::pages::delta_force::controls::{outline_fg, spinner, BtnSz, DButton};
use crate::pages::delta_force::streamer_data::{
    filled_field_count, load_streamer_library, streamer_image_px, total_field_count, StreamerEntry,
};
use crate::pages::delta_force::surface::surface;

#[derive(Default)]
pub struct State {
    pub inited: bool,
    pub entries: Option<Vec<StreamerEntry>>,
    pub error: Option<String>,
}

fn champion_logo() -> Option<rune::Pixels> {
    let cache = crate::images::ImgCache::global()?;
    let bytes: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/champion.webp"));
    cache.bytes("streamer-champion-logo", &bytes[..], 16.0)
}

fn streamer_card(entry: &StreamerEntry, order: usize, s: &AppState) -> El {
    let pal = s.pal();
    let primary = pal.accent;
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };
    let sub_color = if pal.dark { hex(0xA0A0A0) } else { hex(0x4A5568) };
    let avatar_bg = if pal.dark { hex(0x1F1F1F) } else { hex(0xEDF2F7) };

    let filled = filled_field_count(entry);
    let total = total_field_count(entry);
    let mut meta_parts: Vec<String> = Vec::new();
    if !entry.game.is_empty() {
        meta_parts.push(entry.game.clone());
    }
    if let Some(tags) = &entry.tags {
        for t in tags.iter().take(2) {
            if !t.is_empty() {
                meta_parts.push(t.clone());
            }
        }
    }
    let meta = meta_parts.join(" · ");

    let avatar_inner: El = match entry.avatar.as_deref().filter(|a| !a.is_empty()) {
        Some(av) => match streamer_image_px(av, 46.0) {
            Some(px) => el().w_full().h_full().pixels_fit(&px, SurfaceFit::Fill),
            None => el().w_full().h_full(),
        },
        None => col()
            .w_full()
            .h_full()
            .items_center()
            .justify_center()
            .child(icon(&icons::Gamepad2, 22.0).color(primary)),
    };

    let avatar_circle = el()
        .size(50.0, 50.0)
        .radius(25.0)
        .center()
        .fill(avatar_bg)
        .border(2.0, primary.alpha(0x55 as f32 / 255.0))
        .border_layout()
        .clip_rounded(25.0)
        .child(avatar_inner);

    let order_badge = row()
        .px(6.0)
        .radius(R_SM).continuous_corners()
        .fill(primary)
        .items_center()
        .justify_center()
        .child(
            text(format!("{:02}", order))
                .font(ts_lh(10.0, 700.0, 16.0))
                .color(Color::BLACK),
        )
        .pin(None, None, Some(-5.0), Some(-4.0));

    let avatar_wrap = col()
        .size(50.0, 50.0)
        .shrink_by(0.0)
        .child(avatar_circle)
        .child(order_badge);

    let platform_badge = row()
        .px(6.0)
        .radius(999.0)
        .fill(primary.alpha(0x22 as f32 / 255.0))
        .items_center()
        .shrink_by(0.0)
        .child(text(entry.platform.to_uppercase()).font(ts(10.0, 500.0)).color(text_color));

    let mid = col()
        .grow(1.0)
        .min_w(0.0)
        .items_start()
        .gap(4.0)
        .child(
            row()
                .items_center()
                .gap(8.0)
                .max_w_full()
                .child(text(entry.name.clone()).font(ts(16.0, 700.0)).color(text_color).truncate())
                .child(platform_badge),
        )
        .child(text(meta).font(ts(14.0, 400.0)).color(sub_color).truncate().w_full());

    let right = col()
        .items_end()
        .gap(0.0)
        .shrink_by(0.0)
        .child(
            row()
                .items_end()
                .child(text(format!("{filled}")).font(ts_lh(14.0, 600.0, 14.0 * 1.3)).color(text_color))
                .child(text(format!(" / {total}")).font(ts_lh(12.0, 400.0, 12.0 * 1.3)).color(sub_color)),
        )
        .child(
            text(t("streamerSettings.settingsUnit"))
                .font(ts_lh(12.0, 400.0, 12.0 * 1.3))
                .color(sub_color),
        );

    let row_el = row()
        .w_full()
        .items_center()
        .gap(12.0)
        .child(avatar_wrap)
        .child(mid)
        .child(right)
        .child(icon(&icons::ChevronRight, 18.0).color(sub_color).shrink_by(0.0));

    let hover_bg = if s.glass_on {
        None
    } else if pal.dark {
        Some(hex(0x1C1C1C))
    } else {
        Some(hex(0xEDF2F7))
    };

    let card_inner = col()
        .w_full()
        .px(16.0)
        .py(16.0)
        .child(row_el);

    let id_str = entry.id.clone();
    let mut card = surface(card_inner, None, s).on_press(move |s: &mut AppState, _: &mut Tx| {
        s.navigate(&format!("/delta-force/streamers/{id_str}"));
    });
    if let Some(hb) = hover_bg {
        card = card.hover_fill(hb);
    }
    card.key(format!("sd-card-{}", entry.id))
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.streamer_directory;
    let primary = pal.accent;
    let sub_color = if pal.dark { hex(0xA0A0A0) } else { hex(0x4A5568) };

    let header = page_header_mb(&t("streamerSettings.title"), None, true, 8.0, s);

    let count = st.entries.as_ref().map(|e| e.len()).unwrap_or(16);
    let logo_px = champion_logo();
    let logo_el = match logo_px {
        Some(px) => el().size(16.0, 16.0).pixels_fit(&px, SurfaceFit::Fit),
        None => el().size(16.0, 16.0),
    };

    let md_up = cx.window_size().0 >= 768.0;

    let desc_row = row()
        .w_full()
        .mb(24.0)
        .items_end()
        .gap(16.0)
        .child(
            text(tf("streamerSettings.directoryDesc", &[("count", &count.to_string())]))
                .font(ts(14.0, 400.0))
                .color(sub_color)
                .wrap()
                .min_w(0.0)
                .shrink()
                .ml(if md_up { 92.0 } else { 0.0 }),
        )
        .child(el().grow(1.0))
        .child(
            row()
                .items_center()
                .gap(6.0)
                .shrink_by(0.0)
                .child(logo_el)
                .child(text(t("streamerSettings.dataSource")).font(ts(12.0, 400.0)).color(sub_color)),
        );

    let body: El = if let Some(err) = &st.error {
        let retry_icon_color = if s.glass_on { outline_fg(s) } else { primary };
        let retry_btn = DButton::outline_accent(t("streamerSettings.retry"))
            .size(BtnSz::Sm)
            .icon_left(icon(&icons::RefreshCw, 14.0).color(retry_icon_color))
            .build(s, |s: &mut AppState, _: &mut Tx| {
                s.pages.streamer_directory.entries = None;
                s.pages.streamer_directory.error = None;
                s.pages.streamer_directory.inited = false;
            });

        let inner = col()
            .w_full()
            .items_center()
            .gap(12.0)
            .child(
                text(format!("{}：{err}", t("streamerSettings.loadFailed")))
                    .font(ts(14.0, 400.0))
                    .color(sub_color)
                    .align(Align::Center)
                    .wrap()
                    .w_full(),
            )
            .child(retry_btn);
        surface(inner.padding(32.0), None, s).key("sd-body-error")
    } else if st.entries.is_none() {
        col()
            .key("sd-body-loading")
            .w_full()
            .items_center()
            .py(64.0)
            .child(spinner(32.0, primary))
            .child(
                text(t("deltaForce.loading"))
                    .font(ts(14.0, 400.0))
                    .color(sub_color)
                    .mt(12.0),
            )
    } else if let Some(entries) = &st.entries {
        if entries.is_empty() {
            surface(
                col()
                    .w_full()
                    .items_center()
                    .padding(40.0)
                    .child(text(t("streamerSettings.empty")).font(ts(14.0, 400.0)).color(sub_color)),
                None,
                s,
            )
            .key("sd-body-empty")
        } else {
            let mut grid = col().key("sd-body-grid").w_full().auto_fill_columns(260.0).gap(12.0);
            for (i, entry) in entries.iter().enumerate() {
                grid = grid.child(streamer_card(entry, i + 1, s));
            }
            grid
        }
    } else {
        col().key("sd-body-empty")
    };

    col()
        .key("streamer-directory-root")
        .w_full()
        .pt(32.0)
        .pb(32.0)
        .child(header)
        .child(desc_row)
        .child(body)
}

pub fn poll(s: &mut AppState, _now: f64, _tx: &mut Tx) -> bool {
    if !s.pages.streamer_directory.inited {
        s.pages.streamer_directory.inited = true;
        match load_streamer_library() {
            Ok(list) => {
                s.pages.streamer_directory.entries = Some(list);
                s.pages.streamer_directory.error = None;
            }
            Err(e) => {
                s.pages.streamer_directory.entries = None;
                s.pages.streamer_directory.error = Some(e);
            }
        }
        return true;
    }
    false
}
