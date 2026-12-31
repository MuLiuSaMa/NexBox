//! `VideoCard`, `FolderChip` and grid helpers for `NvidiaRecordingPage.tsx`.

use rune::{
    col, el, icon, row, text, BackdropBlur, Color, El, Spring, SurfaceFit, Tx,
};

use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_3XL};
use crate::widgets::{liquid_glass_card, GlassCardOpts};

use super::RecordingVideo;

pub fn grid_row(items: Vec<El>, cols: usize, gap: f32) -> El {
    let mut r = row().w_full().items_stretch().gap(gap);
    let n = items.len();
    for item in items {
        r = r.child(row().grow(1.0).min_w(0.0).items_stretch().child(item.w_full()));
    }
    for _ in n..cols {
        r = r.child(el().grow(1.0));
    }
    r
}

fn ghost_circle_btn(ic: El, help: String, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let pal = s.pal();
    row()
        .size(24.0, 24.0)
        .radius(12.0).continuous_corners()
        .center()
        .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
        .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
        .help(help)
        .on_press(on_press)
        .child(ic)
}

pub fn folder_chip(
    label: String,
    count: usize,
    active: bool,
    select_path: Option<String>,
    delete_path: Option<String>,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let has_del = delete_path.is_some();
    let fg = if active {
        pal.accent
    } else if pal.dark {
        hex(0xFFFFFF)
    } else {
        hex(0x1A202C)
    };
    let chip_bg = if s.glass_on {
        if pal.dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.25) }
    } else if pal.dark {
        hex(0x252525)
    } else {
        hex(0xEDF2F7)
    };
    let border_c = if active {
        pal.accent
    } else if s.glass_on {
        if pal.dark { rgba(255, 255, 255, 0.1) } else { rgba(255, 255, 255, 0.2) }
    } else {
        Color::TRANSPARENT
    };

    let mut chip = row()
        .pl(12.0)
        .pr(if has_del { 6.0 } else { 12.0 })
        .py(6.0)
        .radius(999.0)
        .items_center()
        .fill(chip_bg)
        .border(1.0, border_c)
        .motion(Spring::new(0.15, 0.0))
        .child(text(label).font(ts(12.0, if active { 700.0 } else { 500.0 })).color(fg))
        .child(text(count.to_string()).font(ts(12.0, if active { 700.0 } else { 500.0 })).color(fg.alpha(0.7)).ml(6.0));

    if s.glass_on {
        chip = chip.backdrop_blur(BackdropBlur::new(s.glass_blur.max(8.0)).saturate(1.3));
    }

    chip = chip.on_press(move |s: &mut AppState, _tx: &mut Tx| {
        s.pages.nvidia_recording.active_folder = select_path.clone();
        s.pages.nvidia_recording.rows_dirty = true;
    });

    if let Some(dp) = delete_path {
        let del_bg = if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() };
        let del_hover = if s.glass_on { rgba(229, 62, 62, 0.15) } else { pal.solidify_btn_hover(del_bg, rgba(229, 62, 62, 0.15)) };
        chip = chip.child(
            row()
                .ml(6.0)
                .size(18.0, 18.0)
                .radius(9.0).continuous_corners()
                .center()
                .fill(del_bg)
                .hover(del_hover)
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    super::do_remove_folder(s, dp.clone());
                })
                .child(icon(&icons::X, 12.0).color(fg.alpha(0.7))),
        );
    }

    chip
}

pub fn video_card(v: &RecordingVideo, card_w_est: f32, s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.nvidia_recording;
    let batch = st.batch_mode;
    let selected = st.selected_videos.contains(&v.path);
    let sub_c = if pal.dark { hex(0xCCCCCC) } else { hex(0x718096) };
    let spin = super::spin_angle(s.now);

    // Thumbnail background & content layers.
    let mut thumb_content = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(if pal.dark { hex(0x0D0D0D) } else { hex(0xF3F4F6) });

    let thumb_src = st.thumb_map.get(&v.path).cloned();
    if let Some(tp) = thumb_src {
        let px = crate::images::ImgCache::global().and_then(|c| c.resolve(&tp, 320.0));
        if let Some(px) = px {
            thumb_content = thumb_content.child(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).pixels_fit(&px, SurfaceFit::Fill).inert());
        } else {
            thumb_content = thumb_content.child(
                el()
                    .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .center()
                    .inert()
                    .child(crate::ui::spinner(16.0, pal.accent, spin)),
            );
        }
    } else {
        thumb_content = thumb_content.child(
            el()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .center()
                .inert()
                .child(icon(&icons::Film, 26.0).color(sub_c.alpha(0.6))),
        );
    }

    // Batch selection circle top-left.
    if batch {
        let mut circle = row()
            .size(22.0, 22.0)
            .radius(11.0).continuous_corners()
            .center()
            .border(2.0, if selected { pal.accent } else { rgba(255, 255, 255, 0.9) })
            .fill(if selected { pal.accent } else { rgba(0, 0, 0, 0.35) });
        if selected {
            circle = circle.child(icon(&icons::Check, 13.0).icon_stroke_scale(1.5).color(Color::WHITE));
        }
        thumb_content = thumb_content.child(
            el()
                .pin(Some(8.0), Some(8.0), None, None)
                .size(22.0, 22.0)
                .inert()
                .child(circle),
        );
    }

    // Bottom gradient name overlay (keeps pointer hover for marquee, press falls through to thumb).
    let name_overlay = col()
        .pin(Some(0.0), None, Some(0.0), Some(0.0))
        .px(10.0)
        .pt(32.0)
        .pb(8.0)
        .linear_gradient(
            0.0,
            &[(0.0, rgba(0, 0, 0, 0.72)), (0.55, rgba(0, 0, 0, 0.72)), (1.0, rgba(0, 0, 0, 0.0))],
        )
        .child(super::marquee_text(
            &format!("nv-thumb-{}", v.path),
            &v.name,
            Color::WHITE,
            12.0,
            600.0,
            true,
            (card_w_est - 20.0).max(40.0),
            s,
        ));

    let mut thumb_box = el()
        .w_full()
        .aspect_ratio(16.0 / 9.0)
        .shrink_by(0.0)
        .fill(if pal.dark { hex(0x0D0D0D) } else { hex(0xF3F4F6) })
        .child(thumb_content)
        .child(name_overlay);
    if !batch {
        let v_open = v.clone();
        thumb_box = thumb_box.on_press(move |s: &mut AppState, tx: &mut Tx| {
            super::open_preview_action(s, v_open.clone(), tx);
        });
    }

    let meta_row = row()
        .w_full()
        .items_center()
        .justify_between()
        .child(text(super::format_bytes(v.size)).font(ts(12.0, 400.0)).color(sub_c))
        .child(text(super::time_label(v.modified_ms)).font(ts(12.0, 400.0)).color(sub_c));

    let mut info = col().w_full().px(12.0).py(8.0).child(meta_row);

    if !batch {
        let v_detail = v.clone();
        let p_player = v.path.clone();
        let p_reveal = v.path.clone();
        let v_del = v.clone();
        let actions = row()
            .w_full()
            .justify_end()
            .gap(2.0)
            .mt(4.0)
            .child(ghost_circle_btn(
                icon(&icons::Info, 14.0).color(pal.text),
                t("nvidiaRecording.details"),
                s,
                move |s: &mut AppState, tx: &mut Tx| super::open_detail_action(s, v_detail.clone(), tx),
            ))
            .child(ghost_circle_btn(
                super::media_player_icon(16.0),
                t("nvidiaRecording.openWithPlayer"),
                s,
                move |_s: &mut AppState, _tx: &mut Tx| super::open_with_player_cmd(p_player.clone()),
            ))
            .child(ghost_circle_btn(
                icon(&icons::FolderOpen, 14.0).color(pal.text),
                t("nvidiaRecording.revealInFolder"),
                s,
                move |_s: &mut AppState, _tx: &mut Tx| super::reveal_in_folder_cmd(p_reveal.clone()),
            ))
            .child(ghost_circle_btn(
                icon(&icons::Trash2, 14.0).color(hex(0xE53E3E)),
                t("nvidiaRecording.delete"),
                s,
                move |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.nvidia_recording.delete_targets = vec![v_del.clone()];
                },
            ));
        info = info.child(actions);
    }

    let card_inner = col()
        .w_full()
        .items_stretch()
        .child(thumb_box)
        .child(el().w_full().h(1.0).fill(if pal.dark { hex(0x262626) } else { hex(0xEDF2F7) }))
        .child(info);

    // React VideoCard: <LiquidGlassCard overflow="hidden"> keeps default glow=true (inset:0 overlay).
    let card = liquid_glass_card(card_inner, s, GlassCardOpts::default()).clip_rounded(R_3XL);

    let card = if selected {
        card.border(2.0, pal.accent)
    } else {
        card
    };

    if batch {
        let path = v.path.clone();
        card.on_press(move |s: &mut AppState, _tx: &mut Tx| {
            let set = &mut s.pages.nvidia_recording.selected_videos;
            if set.contains(&path) {
                set.remove(&path);
            } else {
                set.insert(path.clone());
            }
        })
    } else {
        card
    }
}
