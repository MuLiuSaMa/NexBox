//! Card & row components for `SteamPage.tsx` (`UserCard`, `LibraryCard`, `GameCard`,
//! `InventoryGameCard`, `GameCover`, `StatusBadge`, `StatCard`, menu & virtual row renderer).

use std::f32::consts::PI;

use rune::{
    col, el, icon, row, text, Align, Color, El, GridTrack, LineCap, Path, Shape, StrokeStyle,
    SurfaceFit, Tx,
};

use crate::glass;
use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_LG, R_MD, R_XL, R_3XL};
use crate::widgets::{liquid_glass_card, GlassCardOpts};

use super::{SectionKind, SteamGame, SteamInventoryGame, SteamRowEntry, SteamRowKind, SteamUser};

const STEAM_LOGO_BYTES: &[u8] = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/Steam.webp"));

// ── Primitive helpers ───────────────────────────────────────────────────────

pub fn arc_spinner(size: f32, stroke_w: f32, color: Color, _angle: f32) -> El {
    let r = (size * 0.5 - stroke_w * 0.5).max(1.0);
    let c = size * 0.5;
    let path = Path::arc([c, c], r, 0.0, PI * 1.45);
    let st = StrokeStyle::new().with_cap(LineCap::Round);
    let shape = Shape::new().stroke_path_styled(&path, stroke_w, &st, color);
    el().size(size, size)
        .shape(shape)
        .looping(rune::LoopSpec::rotation(0.9).essential(true))
}

fn sub_c(pal: &crate::theme::Pal) -> Color {
    if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) }
}

fn header_c(pal: &crate::theme::Pal) -> Color {
    if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) }
}

fn text_c(pal: &crate::theme::Pal) -> Color {
    if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }
}

fn card_bg(pal: &crate::theme::Pal) -> Color {
    if pal.dark { hex(0x1A1A1A) } else { hex(0xFFFFFF) }
}

fn border_c(pal: &crate::theme::Pal) -> Color {
    pal.solid_card_border()
}

fn title_text(label: impl Into<String>, size: f32, weight: f32, s: &AppState) -> El {
    let pal = s.pal();
    let light_on_dark = pal.dark;
    if light_on_dark {
        text(label.into())
            .font(ts(size, weight))
            .color(Color::WHITE)
            .text_shadow(0.0, 2.0, 6.0, rgba(0, 0, 0, 0.45))
    } else {
        text(label.into())
            .font(ts(size, weight))
            .color(hex(0x141414))
            .text_shadow(0.0, 1.0, 2.0, rgba(255, 255, 255, 0.22))
    }
}

fn pill_badge(label: String, bg: Color, fg: Color, px: f32, py: f32, fs: f32) -> El {
    row()
        .px(px)
        .py(py)
        .radius(999.0)
        .fill(bg)
        .items_center()
        .child(text(label).font(ts(fs, 700.0)).color(fg))
}

fn themed_teal_badge(label: String, dark: bool) -> El {
    if dark {
        pill_badge(label, rgba(56, 178, 172, 0.18), hex(0x81E6D9), 8.0, 2.0, 12.0)
    } else {
        pill_badge(label, rgba(56, 178, 172, 0.14), hex(0x285E61), 8.0, 2.0, 12.0)
    }
}

fn themed_gray_badge(label: String, dark: bool) -> El {
    if dark {
        pill_badge(label, rgba(160, 174, 192, 0.18), hex(0xE2E8F0), 8.0, 2.0, 12.0)
    } else {
        pill_badge(label, rgba(113, 128, 150, 0.14), hex(0x2D3748), 8.0, 2.0, 12.0)
    }
}

fn outline_surface(e: El, s: &AppState) -> El {
    let pal = s.pal();
    if s.glass_on {
        glass::glass_button_surface(e, &pal, true)
    } else {
        e.border(1.0, pal.border_strong).fill(pal.solid_btn_bg()).hover(pal.solid_btn_hover())
    }
}

#[allow(clippy::too_many_arguments)]
fn icon_btn(
    ic: El,
    wh: f32,
    radius: f32,
    outline: bool,
    help: Option<String>,
    loading: bool,
    disabled: bool,
    danger: bool,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let mut hover_bg = if danger { rgba(229, 62, 62, 0.12) } else { pal.hover };
    let mut bg = Color::TRANSPARENT;
    if !s.glass_on {
        bg = pal.solidify_btn_bg(bg);
        hover_bg = pal.solidify_btn_hover(bg, hover_bg);
    }
    let off = loading || disabled;
    let mut e = row()
        .size(wh, wh)
        .radius(radius)
        .items_center()
        .justify_center()
        .fill(bg)
        .disabled(off);
    if !outline {
        e = e.hover(hover_bg);
    }
    if let Some(h) = help {
        e = e.help(h);
    }
    if !off {
        e = e.on_press(on_press);
    } else if !outline {
        e = e.opacity(0.65);
    }
    if outline {
        e = outline_surface(e, s);
    }
    let child = if loading {
        arc_spinner(14.0, 2.0, pal.accent, super::spin_angle(s.now))
    } else {
        ic
    };
    e.child(child)
}

fn outline_btn(label: String, wh_h: f32, radius: f32, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let pal = s.pal();
    let e = row()
        .h(wh_h)
        .px(12.0)
        .radius(radius)
        .continuous_corners()
        .items_center()
        .justify_center()
        .fill(Color::TRANSPARENT);
    outline_surface(e, s)
        .on_press(on_press)
        .child(text(label).font(ts(14.0, 500.0)).color(if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) }))
}

fn status_badge(running: bool, s: &AppState) -> El {
    let pal = s.pal();
    let bg = if running {
        if pal.dark { rgba(72, 187, 120, 0.20) } else { rgba(72, 187, 120, 0.16) }
    } else if pal.dark {
        rgba(160, 174, 192, 0.18)
    } else {
        rgba(113, 128, 150, 0.14)
    };
    let fg = if running {
        if pal.dark { hex(0x9AE6B4) } else { hex(0x22543D) }
    } else if pal.dark {
        hex(0xE2E8F0)
    } else {
        hex(0x2D3748)
    };
    let dot_c = if running { hex(0x48BB78) } else { hex(0xA0AEC0) };
    row()
        .px(12.0)
        .py(4.0)
        .radius(999.0)
        .fill(bg)
        .items_center()
        .gap(6.0)
        .child(el().size(8.0, 8.0).radius(999.0).fill(dot_c))
        .child(text(if running { t("steam.running") } else { t("steam.notRunning") }).font(ts(12.0, 400.0)).color(fg))
}

fn make_card(inner: El, s: &AppState, radius: f32) -> El {
    if s.glass_on {
        liquid_glass_card(inner, s, GlassCardOpts { radius, ..Default::default() })
    } else {
        let pal = s.pal();
        inner
            .radius(radius)
            .continuous_corners()
            .fill(card_bg(&pal))
            .border(1.0, border_c(&pal))
    }
}

fn stat_card(ic: &'static rune::Icon, label: String, value: String, s: &AppState) -> El {
    let pal = s.pal();
    let val_c = if s.glass_on { header_c(&pal) } else { text_c(&pal) };
    let inner = row()
        .px(16.0)
        .py(8.0)
        .items_center()
        .gap(8.0)
        .child(icon(ic, 16.0).color(pal.accent))
        .child(text(label).font(ts(14.0, 400.0)).color(sub_c(&pal)))
        .child(text(value).font(ts(14.0, 700.0)).color(val_c));
    make_card(inner, s, R_3XL)
}

fn grid_row(items: Vec<El>, cols: usize, gap: f32) -> El {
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

// ── Components ──────────────────────────────────────────────────────────────

fn logo_el(size: f32) -> El {
    let base = el().size(size, size);
    if let Some(cache) = crate::images::ImgCache::global() {
        if let Some(px) = cache.bytes("steam-logo-128", &STEAM_LOGO_BYTES[..], 64.0) {
            return base.pixels_fit(&px, SurfaceFit::Fit);
        }
    }
    base
}

fn top_bar(s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.steam;
    let spin = super::spin_angle(s.now);

    let mut left = row()
        .items_center()
        .gap(12.0)
        .min_w(0.0)
        .child(logo_el(64.0))
        .child(title_text("Steam", 30.0, 700.0, s));

    if let Some(data) = &st.data {
        left = left.child(status_badge(data.install_info.is_running, s));
        if !data.install_info.is_running {
            let loading = st.launching_steam;
            let mut b = row()
                .h(32.0)
                .px(12.0)
                .radius(R_LG)
                .continuous_corners()
                .items_center()
                .justify_center()
                .gap(6.0)
                .fill(pal.accent)
                .hover(if s.glass_on { pal.accent.alpha(0.85) } else { pal.solidify_btn_hover(pal.accent, pal.accent.alpha(0.85)) })
                .disabled(loading);
            if !loading {
                b = b.on_press(|s: &mut AppState, _tx: &mut Tx| super::launch_steam_action(s));
            } else {
                b = b.opacity(0.85);
            }
            if loading {
                b = b.child(arc_spinner(14.0, 2.0, Color::WHITE, spin));
            } else {
                b = b.child(icon(&icons::LuPlay, 14.0).color(Color::WHITE));
            }
            b = b.child(
                text(if loading { t("steam.launchingSteam") } else { t("steam.launchSteam") })
                    .font(ts(14.0, 500.0))
                    .color(Color::WHITE),
            );
            left = left.child(b);
        }
    }

    let refresh = icon_btn(
        icon(&icons::LuRefreshCw, 16.0).color(text_c(&pal)),
        32.0,
        R_LG,
        true,
        Some(t("steam.refresh")),
        st.loading,
        false,
        false,
        s,
        |s: &mut AppState, _tx: &mut Tx| super::refresh_all(s),
    );

    let right = row()
        .items_center()
        .gap(12.0)
        .child(super::search_input_view(s))
        .child(refresh);

    row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(12.0)
        .child(left)
        .child(right)
}

fn main_stats(s: &AppState) -> El {
    let mut r = row().w_full().flex_wrap().gap(16.0);
    if let Some(data) = &s.pages.steam.data {
        let total_size: u64 = data.games.iter().map(|g| g.size_on_disk).sum();
        r = r.child(stat_card(&icons::LuGamepad2, t("steam.totalGames"), data.games.len().to_string(), s));
        r = r.child(stat_card(&icons::LuHardDrive, t("steam.totalSize"), super::format_size(total_size), s));
        r = r.child(stat_card(&icons::LuUsers, t("steam.accountCount"), data.users.len().to_string(), s));
        r = r.child(stat_card(&icons::LuHardDrive, t("steam.libraries"), data.libraries.len().to_string(), s));
        if let Some(p) = &data.install_info.install_path {
            r = r.child(stat_card(&icons::LuHardDrive, t("steam.installPath"), p.clone(), s));
        }
    }
    r
}

fn section_header(section: SectionKind, s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.steam;

    let mut left = row().items_center().gap(8.0);
    let open = match section {
        SectionKind::Accounts => {
            left = left
                .child(icon(&icons::LuUsers, 18.0).color(pal.accent))
                .child(title_text(t("steam.accounts"), 18.0, 700.0, s))
                .child(themed_teal_badge(st.data.as_ref().map(|d| d.users.len()).unwrap_or(0).to_string(), pal.dark));
            st.show_users
        }
        SectionKind::Libraries => {
            left = left
                .child(icon(&icons::LuHardDrive, 18.0).color(pal.accent))
                .child(title_text(t("steam.libraries"), 18.0, 700.0, s))
                .child(themed_teal_badge(st.data.as_ref().map(|d| d.libraries.len()).unwrap_or(0).to_string(), pal.dark));
            st.show_libraries
        }
        SectionKind::Inventory => {
            left = left
                .child(icon(&icons::LuLibrary, 18.0).color(pal.accent))
                .child(title_text(t("steam.inventoryGames"), 18.0, 700.0, s))
                .child(themed_teal_badge(st.inventory.as_ref().map(|i| i.stats.total).unwrap_or(0).to_string(), pal.dark));
            // React renders `inventorySourceCache` badge unconditionally with orange scheme.
            let orange_bg = if pal.dark { rgba(237, 137, 54, 0.20) } else { rgba(237, 137, 54, 0.16) };
            let orange_fg = if pal.dark { hex(0xF6AD55) } else { hex(0x9C4221) };
            left = left.child(pill_badge(t("steam.inventorySourceCache"), orange_bg, orange_fg, 8.0, 2.0, 12.0));
            if st.loading_inventory {
                left = left.child(arc_spinner(16.0, 2.0, pal.accent, super::spin_angle(s.now)));
            }
            st.show_inventory
        }
    };

    let chevron = icon(if open { &icons::LuChevronUp } else { &icons::LuChevronDown }, 16.0).color(pal.text);

    row()
        .w_full()
        .items_center()
        .justify_between()
        .child(left)
        .child(
            row()
                .size(32.0, 32.0)
                .radius(R_MD)
                .center()
                .hover(pal.hover)
                .child(chevron),
        )
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            let st = &mut s.pages.steam;
            match section {
                SectionKind::Accounts => st.show_users = !st.show_users,
                SectionKind::Libraries => st.show_libraries = !st.show_libraries,
                SectionKind::Inventory => st.show_inventory = !st.show_inventory,
            }
            st.rows_dirty = true;
        })
}

fn user_card(u: &SteamUser, s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.steam;
    let spin = super::spin_angle(s.now);
    let is_switching = st.switching_account.as_deref() == Some(u.account_name.as_str());
    let is_loading_avatar = st.loading_avatars.contains(&u.steam_id64);

    let display_name = if !u.persona_name.is_empty() {
        u.persona_name.clone()
    } else if !u.account_name.is_empty() {
        u.account_name.clone()
    } else {
        "Unknown".to_string()
    };

    let avatar_src = u
        .avatar_medium_url
        .as_deref()
        .filter(|x| !x.is_empty())
        .or_else(|| u.avatar_url.as_deref().filter(|x| !x.is_empty()))
        .map(|x| x.to_string());

    let avatar_el: El = if let Some(src) = avatar_src {
        let px = crate::images::ImgCache::global().and_then(|c| c.resolve(&src, 36.0));
        if let Some(px) = px {
            el().size(36.0, 36.0).radius(999.0).clip_rounded(999.0).pixels_fit(&px, SurfaceFit::Fill)
        } else {
            el()
                .size(36.0, 36.0)
                .radius(999.0)
                .fill(pal.accent.alpha(0.082))
                .center()
                .child(arc_spinner(16.0, 2.0, pal.accent, spin))
        }
    } else if is_loading_avatar {
        el()
            .size(36.0, 36.0)
            .radius(999.0)
            .fill(pal.accent.alpha(0.082))
            .center()
            .child(arc_spinner(16.0, 2.0, pal.accent, spin))
    } else {
        el()
            .size(36.0, 36.0)
            .center()
            .child(icon(&icons::LuCircleUser, 36.0).color(if u.most_recent { pal.accent } else { sub_c(&pal) }))
    };

    let mut actions = row().items_center().gap(4.0);
    if !u.most_recent {
        let acc_name = u.account_name.clone();
        actions = actions.child(icon_btn(
            icon(&icons::LuCircleDot, 16.0).color(pal.accent),
            32.0,
            R_MD,
            false,
            Some(t("steam.switchAccount")),
            is_switching,
            is_switching,
            false,
            s,
            move |s: &mut AppState, _tx: &mut Tx| super::do_switch_account(s, acc_name.clone()),
        ));
    }
    let u_for_del = u.clone();
    actions = actions.child(icon_btn(
        icon(&icons::LuTrash2, 16.0).color(hex(0xF56565)),
        32.0,
        R_MD,
        false,
        Some(t("steam.deleteAccount")),
        false,
        false,
        true,
        s,
        move |s: &mut AppState, _tx: &mut Tx| {
            s.pages.steam.delete_target = Some(u_for_del.clone());
        },
    ));
    if u.most_recent {
        actions = actions.child(el().size(16.0, 16.0).radius(999.0).fill(pal.accent));
    }

    let inner = row()
        .w_full()
        .padding(16.0)
        .items_center()
        .gap(12.0)
        .child(avatar_el)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(display_name).font(ts(14.0, 700.0)).color(header_c(&pal)).truncate())
                .child(text(if u.account_name.is_empty() { "-".to_string() } else { u.account_name.clone() }).font(ts(12.0, 400.0)).color(sub_c(&pal)).truncate())
                .child(text(format!("ID: {}", super::steam_id64_to32(&u.steam_id64))).font(ts(10.0, 400.0)).color(sub_c(&pal)).mt(2.0).truncate()),
        )
        .child(actions);

    let mut card = make_card(inner, s, R_3XL);
    if u.most_recent {
        let badge = row()
            .pin(None, Some(-1.0), Some(-1.0), None)
            .px(8.0)
            .py(2.0)
            .fill(pal.accent)
            .corners([0.0, R_XL, 0.0, R_MD])
            .continuous_corners()
            .raise()
            .child(text(t("steam.currentUser")).font(ts(10.0, 700.0)).color(Color::WHITE));
        card = card.child(badge);
    }
    card
}

fn library_card(lib: &super::LibCardData, s: &AppState) -> El {
    let pal = s.pal();
    let total_disk = if lib.total_size > 0 { lib.total_size } else { lib.game_size };
    let used_percent = if total_disk > 0 { (lib.game_size as f64 / total_disk as f64) * 100.0 } else { 0.0 };
    let used_percent_str = if total_disk > 0 { format!("{used_percent:.1}") } else { "0.0".to_string() };
    let size_text = if lib.total_size > 0 {
        format!("{} / {}", super::format_size(lib.game_size), super::format_size(total_disk))
    } else {
        super::format_size(lib.game_size)
    };
    let frac = (used_percent / 100.0).clamp(0.0, 1.0) as f32;

    let progress_bg = if pal.dark { hex(0x333333) } else { hex(0xEDF2F7) };
    let track = el()
        .w_full()
        .h(6.0)
        .radius(999.0)
        .fill(progress_bg)
        .clip_rounded(999.0)
        .grid_columns(&[
            GridTrack::new(0.0, frac * 2.0),
            GridTrack::new(0.0, ((1.0 - frac).max(0.0)) * 2.0),
        ])
        .child(
            el()
                .grid_place(0, 1, 0, 1)
                .h(6.0)
                .min_w(2.0)
                .radius(999.0)
                .fill(pal.accent),
        )
        .child(el().grid_place(1, 1, 0, 1).h(6.0));

    let mut mid = col()
        .grow(1.0)
        .min_w(0.0)
        .items_start()
        .child(text(lib.path.clone()).font(ts(14.0, 500.0)).color(header_c(&pal)).truncate().max_w_full().help(lib.path.clone()));
    if !lib.label.is_empty() {
        mid = mid.child(text(lib.label.clone()).font(ts(12.0, 400.0)).color(sub_c(&pal)));
    }
    mid = mid
        .child(
            row()
                .mt(4.0)
                .items_center()
                .gap(12.0)
                .child(text(format!("{} {}", lib.game_count, t("steam.games"))).font(ts(10.0, 400.0)).color(sub_c(&pal)))
                .child(text(size_text).font(ts(10.0, 400.0)).color(sub_c(&pal))),
        )
        .child(col().w_full().mt(8.0).child(track))
        .child(
            text(format!(
                "{}: {}% {}",
                t("steam.diskUsage"),
                used_percent_str,
                if lib.free_size > 0 { format!("· {}: {}", t("steam.free"), super::format_size(lib.free_size)) } else { String::new() }
            ))
            .font(ts(10.0, 400.0))
            .color(sub_c(&pal))
            .mt(4.0),
        );

    let inner = row()
        .w_full()
        .padding(16.0)
        .items_start()
        .gap(12.0)
        .child(icon(&icons::LuHardDrive, 20.0).color(pal.accent).mt(4.0))
        .child(mid);
    make_card(inner, s, R_3XL)
}

fn game_cover(app_id: u32, name: &str, top_badge: Option<El>, s: &AppState) -> El {
    let pal = s.pal();
    let placeholder_bg = if pal.dark { hex(0x0A0A0A) } else { hex(0xEDF2F7) };
    let url = super::get_game_cover_url(app_id);
    let px = crate::images::ImgCache::global().and_then(|c| c.resolve(&url, 240.0));

    let mut cover = el()
        .w_full()
        .h(90.0)
        .continuous_corners()
        .fill(placeholder_bg)
        .clip_corners([R_3XL, R_3XL, 0.0, 0.0]);
    cover.vis.set_radii([R_3XL, R_3XL, 0.0, 0.0]);

    if let Some(px) = px {
        cover = cover.child(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).pixels_fit(&px, SurfaceFit::Fill).inert());
    } else {
        cover = cover.child(
            el()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .center()
                .inert()
                .child(icon(&icons::LuGamepad2, 28.0).color(sub_c(&pal))),
        );
    }

    cover = cover
        .child(
            el()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .linear_gradient(PI, &[(0.0, rgba(0, 0, 0, 0.0)), (1.0, rgba(0, 0, 0, 0.7))])
                .inert(),
        )
        .child(
            col()
                .pin(Some(12.0), None, Some(12.0), Some(8.0))
                .inert()
                .child(
                    text(name.to_string())
                        .font(ts(14.0, 700.0))
                        .color(Color::WHITE)
                        .truncate()
                        .text_shadow(0.0, 1.0, 4.0, rgba(0, 0, 0, 0.8)),
                ),
        );

    if let Some(b) = top_badge {
        cover = cover.child(b);
    }
    cover
}

fn playtime_line(playtime_min: u64, last_played: i64, _s: &AppState) -> String {
    let pt = if playtime_min > 0 { super::format_playtime(playtime_min) } else { String::new() };
    let sep = if playtime_min > 0 && last_played > 0 { " · " } else { "" };
    let lp = if last_played > 0 {
        format!("{} {}", t("steam.lastPlayed"), super::format_last_played(last_played))
    } else {
        String::new()
    };
    format!("{pt}{sep}{lp}")
}

fn installed_game_card(g: &SteamGame, s: &AppState) -> El {
    let pal = s.pal();
    let is_launching = s.pages.steam.launching_app_id == Some(g.app_id);
    let is_downloading = g.bytes_downloaded > 0 && g.bytes_downloaded < g.bytes_to_download;
    let progress = if g.bytes_to_download > 0 {
        ((g.bytes_downloaded as f64 / g.bytes_to_download as f64) * 100.0).round() as i64
    } else {
        0
    };

    let dl_badge = if is_downloading {
        Some(
            row()
                .pin(None, Some(8.0), Some(8.0), None)
                .px(6.0)
                .py(2.0)
                .radius(R_MD)
                .continuous_corners()
                .fill(hex(0x3182CE))
                .child(text(format!("{progress}%")).font(ts(10.0, 700.0)).color(Color::WHITE)),
        )
    } else {
        None
    };

    let cover = game_cover(g.app_id, &g.name, dl_badge, s);

    let mut action_btn = row()
        .h(24.0)
        .grow(1.0)
        .min_w(0.0)
        .px(8.0)
        .radius(R_LG)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(4.0)
        .fill(pal.accent)
        .hover(if s.glass_on { pal.accent.alpha(0.85) } else { pal.solidify_btn_hover(pal.accent, pal.accent.alpha(0.85)) })
        .disabled(is_launching);
    if !is_launching {
        let app_id = g.app_id;
        action_btn = action_btn.on_press(move |s: &mut AppState, _tx: &mut Tx| super::do_launch_game(s, app_id));
    } else {
        action_btn = action_btn.opacity(0.85);
    }
    if is_launching {
        action_btn = action_btn.child(arc_spinner(12.0, 2.0, Color::WHITE, super::spin_angle(s.now)));
    } else {
        action_btn = action_btn.child(icon(&icons::LuPlay, 12.0).color(Color::WHITE));
    }
    action_btn = action_btn.child(
        text(if is_launching { t("steam.launching") } else { t("steam.launch") })
            .font(ts(12.0, 500.0))
            .color(Color::WHITE)
            .truncate(),
    );

    let app_id = g.app_id;
    let g_name = g.name.clone();
    let lib_path = g.library_path.clone();
    let inst_dir = g.install_dir.clone();
    let menu_btn = icon_btn(
        icon(&icons::LuEllipsisVertical, 14.0).color(text_c(&pal)),
        24.0,
        R_LG,
        true,
        Some("more".to_string()),
        false,
        false,
        false,
        s,
        move |s: &mut AppState, _tx: &mut Tx| {
            if s.pages.steam.open_menu.as_ref().map(|m| m.app_id) == Some(app_id) {
                s.pages.steam.open_menu = None;
            } else {
                s.pages.steam.open_menu = Some(super::SteamMenuState {
                    app_id,
                    name: g_name.clone(),
                    library_path: lib_path.clone(),
                    install_dir: inst_dir.clone(),
                });
            }
        },
    )
    .key(format!("steam-menu-trigger-{app_id}"));

    let buttons = row()
        .w_full()
        .items_center()
        .gap(6.0)
        .mt(4.0)
        .child(action_btn)
        .child(menu_btn);

    let info = col()
        .w_full()
        .padding(12.0)
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(
                    row()
                        .w_full()
                        .justify_between()
                        .items_center()
                        .child(text(format!("AppID: {}", g.app_id)).font(ts(10.0, 400.0)).color(sub_c(&pal)).truncate())
                        .child(text(super::format_size(g.size_on_disk)).font(ts(10.0, 400.0)).color(sub_c(&pal))),
                )
                .child(
                    text(playtime_line(g.playtime_minutes, g.last_played, s))
                        .font(ts_lh(10.0, 400.0, 16.0))
                        .color(sub_c(&pal))
                        .h(16.0)
                        .w_full()
                        .truncate(),
                )
                .child(text(super::format_date(g.last_updated)).font(ts_lh(10.0, 400.0, 14.5)).color(sub_c(&pal)).truncate())
                .child(buttons),
        );

    make_card(col().w_full().items_stretch().child(cover).child(info).clip_rounded(R_3XL), s, R_3XL)
}

fn inventory_game_card(g: &SteamInventoryGame, s: &AppState) -> El {
    let pal = s.pal();
    let is_launching = s.pages.steam.launching_app_id == Some(g.app_id);

    let status_b = row()
        .pin(None, Some(8.0), Some(8.0), None)
        .px(6.0)
        .py(2.0)
        .radius(R_MD)
        .continuous_corners()
        .fill(if g.installed { hex(0x38A169) } else { hex(0x718096) })
        .child(
            text(if g.installed { t("steam.installedBadge") } else { t("steam.notInstalledBadge") })
                .font(ts(10.0, 700.0))
                .color(Color::WHITE),
        );

    let cover = game_cover(g.app_id, &g.name, Some(status_b), s);

    let mut action_btn = row()
        .h(24.0)
        .grow(1.0)
        .min_w(0.0)
        .px(8.0)
        .radius(R_LG)
        .continuous_corners()
        .items_center()
        .justify_center()
        .gap(4.0)
        .fill(pal.accent)
        .hover(if s.glass_on { pal.accent.alpha(0.85) } else { pal.solidify_btn_hover(pal.accent, pal.accent.alpha(0.85)) })
        .disabled(is_launching);
    if !is_launching {
        let app_id = g.app_id;
        let installed = g.installed;
        action_btn = action_btn.on_press(move |s: &mut AppState, _tx: &mut Tx| {
            if installed {
                super::do_launch_game(s, app_id);
            } else {
                super::do_install_game(app_id);
            }
        });
    } else {
        action_btn = action_btn.opacity(0.85);
    }
    if is_launching {
        action_btn = action_btn.child(arc_spinner(12.0, 2.0, Color::WHITE, super::spin_angle(s.now)));
    } else {
        action_btn = action_btn.child(icon(if g.installed { &icons::LuPlay } else { &icons::LuDownload }, 12.0).color(Color::WHITE));
    }
    action_btn = action_btn.child(
        text(if is_launching {
            t("steam.launching")
        } else if g.installed {
            t("steam.launch")
        } else {
            t("steam.install")
        })
        .font(ts(12.0, 500.0))
        .color(Color::WHITE)
        .truncate(),
    );

    let app_id = g.app_id;
    let store_btn = icon_btn(
        icon(&icons::LuExternalLink, 14.0).color(text_c(&pal)),
        24.0,
        R_LG,
        true,
        Some(t("steam.storePage")),
        false,
        false,
        false,
        s,
        move |_s: &mut AppState, _tx: &mut Tx| super::do_open_store(app_id),
    );

    let mut size_row = row()
        .w_full()
        .justify_between()
        .items_center()
        .child(text(format!("AppID: {}", g.app_id)).font(ts(10.0, 400.0)).color(sub_c(&pal)).truncate());
    if g.size_on_disk > 0 {
        size_row = size_row.child(text(super::format_size(g.size_on_disk)).font(ts(10.0, 400.0)).color(sub_c(&pal)));
    }

    let info = col()
        .w_full()
        .padding(12.0)
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(size_row)
                .child(
                    text(playtime_line(g.playtime_minutes, g.last_played, s))
                        .font(ts_lh(10.0, 400.0, 16.0))
                        .color(sub_c(&pal))
                        .h(16.0)
                        .w_full()
                        .truncate(),
                )
                .child(row().w_full().items_center().gap(6.0).mt(4.0).child(action_btn).child(store_btn)),
        );

    make_card(col().w_full().items_stretch().child(cover).child(info).clip_rounded(R_3XL), s, R_3XL)
}

fn empty_users_card(s: &AppState) -> El {
    let pal = s.pal();
    let inner = col()
        .w_full()
        .padding(24.0)
        .items_center()
        .child(
            col()
                .items_center()
                .gap(8.0)
                .child(icon(&icons::LuUsers, 32.0).color(sub_c(&pal)))
                .child(text(t("steam.noAccounts")).font(ts(14.0, 400.0)).color(sub_c(&pal)).align(Align::Center).wrap()),
        );
    inner
        .radius(R_3XL)
        .continuous_corners()
        .fill(card_bg(&pal))
        .border(1.0, border_c(&pal))
}

fn empty_libs_card(s: &AppState) -> El {
    let pal = s.pal();
    let mut v = col()
        .items_center()
        .gap(8.0)
        .child(icon(&icons::LuHardDrive, 32.0).color(sub_c(&pal)))
        .child(text(t("steam.noLibraries")).font(ts(14.0, 400.0)).color(sub_c(&pal)).align(Align::Center).wrap());
    if let Some(p) = s.pages.steam.data.as_ref().and_then(|d| d.install_info.install_path.clone()) {
        v = v.child(text(format!("{}: {}", t("steam.installPath"), p)).font(ts(12.0, 400.0)).color(sub_c(&pal)).align(Align::Center).wrap());
    }
    col().w_full().padding(24.0).items_center().child(v)
        .radius(R_3XL)
        .continuous_corners()
        .fill(card_bg(&pal))
        .border(1.0, border_c(&pal))
}

fn inv_stats(s: &AppState) -> El {
    let mut r = row().w_full().flex_wrap().gap(16.0);
    if let Some(inv) = &s.pages.steam.inventory {
        if let Some(cu) = &inv.current_user {
            let name = if !cu.persona_name.is_empty() { cu.persona_name.clone() } else { cu.account_name.clone() };
            r = r
                .child(stat_card(&icons::LuCircleUser, t("steam.currentAccount"), name, s))
                .child(stat_card(&icons::LuLibrary, t("steam.inventoryTotal"), inv.stats.total.to_string(), s))
                .child(stat_card(&icons::LuCircleDot, t("steam.inventoryInstalledCount"), inv.stats.installed.to_string(), s))
                .child(stat_card(&icons::LuCircle, t("steam.inventoryNotInstalledCount"), inv.stats.not_installed.to_string(), s));
            let pt = super::format_playtime(inv.stats.total_playtime_minutes);
            r = r.child(stat_card(
                &icons::LuClock3,
                t("steam.totalPlaytime"),
                if pt.is_empty() { "0".to_string() } else { pt },
                s,
            ));
        }
    }
    r
}

fn game_cols_for(s: &AppState, win_w: f32) -> usize {
    let _ = s;
    super::game_cols(win_w)
}

fn row_body(s: &AppState, kind: &SteamRowKind, win_w: f32) -> El {
    let pal = s.pal();
    match kind {
        SteamRowKind::TopBar => top_bar(s),
        SteamRowKind::Stats => main_stats(s),
        SteamRowKind::SectionHeader(sec) => section_header(*sec, s),
        SteamRowKind::UsersRow(users) => {
            let cards: Vec<El> = users.iter().map(|u| user_card(u, s)).collect();
            grid_row(cards, super::user_cols(win_w), 12.0)
        }
        SteamRowKind::UsersEmpty => empty_users_card(s),
        SteamRowKind::LibsRow(libs) => {
            let cards: Vec<El> = libs.iter().map(|l| library_card(l, s)).collect();
            grid_row(cards, super::lib_cols(win_w), 12.0)
        }
        SteamRowKind::LibsEmpty => empty_libs_card(s),
        SteamRowKind::InvStats => inv_stats(s),
        SteamRowKind::InvRow(games) => {
            let cards: Vec<El> = games.iter().map(|g| inventory_game_card(g, s)).collect();
            grid_row(cards, game_cols_for(s, win_w), 16.0)
        }
        SteamRowKind::InvEmpty { has_search } => {
            let msg = if *has_search { t("steam.noSearchResults") } else { t("steam.inventoryEmpty") };
            col()
                .w_full()
                .py(64.0)
                .items_center()
                .gap(12.0)
                .child(icon(&icons::LuLibrary, 40.0).color(sub_c(&pal)))
                .child(text(msg).font(ts(16.0, 400.0)).color(sub_c(&pal)))
        }
        SteamRowKind::InvMore { remaining } => {
            let label = format!("{} ({})", t("steam.loadMore"), remaining);
            col().w_full().items_center().child(outline_btn(label, 32.0, R_LG, s, |s: &mut AppState, _tx: &mut Tx| {
                s.pages.steam.visible_count += 120;
                s.pages.steam.rows_dirty = true;
            }))
        }
        SteamRowKind::Divider => el().w_full().h(1.0).fill(border_c(&pal)),
        SteamRowKind::InstalledHeader { filtered_count, total_count, has_search } => {
            let badge_label = if *has_search {
                format!("{filtered_count} / {total_count}")
            } else {
                filtered_count.to_string()
            };
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(icon(&icons::LuGamepad2, 18.0).color(pal.accent))
                .child(title_text(t("steam.installedGames"), 18.0, 700.0, s))
                .child(themed_teal_badge(badge_label, pal.dark))
        }
        SteamRowKind::GroupHeader { drive_label, path, label, count, total_size } => {
            let mut r = row().w_full().items_center().flex_wrap().gap(8.0).child(
                icon(&icons::LuHardDrive, 16.0).color(pal.accent),
            );
            r = r.child(title_text(drive_label.clone(), 16.0, 700.0, s).truncate());
            if !path.is_empty() {
                r = r.child(text(path.clone()).font(ts(12.0, 400.0)).color(sub_c(&pal)).truncate());
            }
            if !label.is_empty() {
                r = r.child(themed_teal_badge(label.clone(), pal.dark));
            }
            r = r
                .child(themed_gray_badge(format!("{count} {}", t("steam.games")), pal.dark))
                .child(text(super::format_size(*total_size)).font(ts(12.0, 400.0)).color(sub_c(&pal)));
            r
        }
        SteamRowKind::GameRow(games) => {
            let cards: Vec<El> = games.iter().map(|g| installed_game_card(g, s)).collect();
            grid_row(cards, game_cols_for(s, win_w), 16.0)
        }
        SteamRowKind::InstalledEmpty { has_search } => {
            let msg = if *has_search { t("steam.noSearchResults") } else { t("steam.noGames") };
            col()
                .w_full()
                .py(80.0)
                .items_center()
                .gap(12.0)
                .child(icon(&icons::LuGamepad2, 40.0).color(sub_c(&pal)))
                .child(text(msg).font(ts(16.0, 400.0)).color(sub_c(&pal)))
        }
    }
}

pub fn build_row_entry(s: &AppState, entry: &SteamRowEntry, _inner_w: f32, win_w: f32) -> El {
    let body = row_body(s, &entry.kind, win_w);
    col().w_full().pb(entry.pb).child(body)
}
