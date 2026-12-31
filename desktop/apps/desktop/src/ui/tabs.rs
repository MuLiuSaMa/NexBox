use rune::{row, text, BackdropBlur, Color, Cx, El, Spring, Tx};

use crate::glass;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts};

/// Island-style tab bar (1:1 `island-tabs.tsx` + Rule 51: no shadows, continuous corners,
/// accent sliding pill, translucent hover, selected contrast text).
/// Items are `(label, icon: Option<El>)` built by caller via `tab_item(label, icon)` or simple strings.
pub fn island_tabs(
    id: &str,
    labels: &[String],
    active: usize,
    framed: bool,
    s: &AppState,
    cx: &mut Cx<AppState>,
    on_select: impl Fn(&mut AppState, usize, &mut Tx) + 'static,
) -> El {
    island_tabs_full(id, &labels.iter().map(|l| (l.as_str(), None)).collect::<Vec<_>>(), active, framed, false, s, cx, on_select)
}

pub fn island_tab_bar(
    id: &str,
    labels: &[&str],
    active: usize,
    s: &AppState,
    cx: &mut Cx<AppState>,
    on_select: impl Fn(&mut AppState, usize, &mut Tx) + 'static,
) -> El {
    island_tabs_full(id, &labels.iter().map(|l| (*l, None)).collect::<Vec<_>>(), active, true, false, s, cx, on_select)
}

pub fn island_tabs_full(
    id: &str,
    items: &[(&str, Option<El>)],
    active: usize,
    framed: bool,
    wrap: bool,
    s: &AppState,
    cx: &mut Cx<AppState>,
    on_select: impl Fn(&mut AppState, usize, &mut Tx) + 'static,
) -> El {
    island_tabs_impl(id, items, active, framed, wrap, false, s, cx, on_select)
}

pub fn island_tab_bar_no_anim(
    id: &str,
    labels: &[&str],
    active: usize,
    s: &AppState,
    cx: &mut Cx<AppState>,
    on_select: impl Fn(&mut AppState, usize, &mut Tx) + 'static,
) -> El {
    island_tabs_impl(id, &labels.iter().map(|l| (*l, None)).collect::<Vec<_>>(), active, true, false, true, s, cx, on_select)
}

fn island_tabs_impl(
    id: &str,
    items: &[(&str, Option<El>)],
    active: usize,
    framed: bool,
    wrap: bool,
    instant: bool,
    s: &AppState,
    cx: &mut Cx<AppState>,
    on_select: impl Fn(&mut AppState, usize, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let glass_on = s.glass_on;
    let bar_key = format!("{id}-bar");
    let pill_key = format!("{id}-pill");

    let mut bar = row()
        .key(bar_key.clone())
        .items_center()
        .max_w_full()
        .min_w(0.0)
        .border_layout();

    if framed {
        bar = bar.gap(8.0).px(8.0).py(8.0).radius(48.0).continuous_corners();
        if glass_on {
            bar = bar
                .fill(if pal.dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.25) })
                .backdrop_blur(BackdropBlur::new(s.glass_blur.max(1.0)));
            bar = bar.child(glass::glow_border_overlay(48.0, if pal.dark { rgba(255, 255, 255, 0.5) } else { rgba(255, 255, 255, 0.8) }, 1.5));
        } else {
            bar = bar
                .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
                .border(1.0, if pal.dark { rgba(51, 51, 51, 0.5) } else { rgba(200, 200, 200, 0.3) });
        }
        if wrap {
            bar = bar.w_full().flex_wrap();
        } else {
            bar = bar.scroll_x();
        }
    } else if wrap {
        bar = bar.w_full().flex_wrap().gap(8.0);
    } else {
        bar = bar.gap(8.0);
    }

    // Highlight pill measured from active tab's laid-out rect relative to bar's inner origin.
    let bar_inner_x = if framed { 8.0 } else { 0.0 };
    let bar_inner_y = if framed { 8.0 } else { 0.0 };
    let tab_rect = if active < items.len() {
        cx.layout(&format!("{id}-tab-{active}"))
    } else {
        None
    };
    let bar_rect = cx.layout(&bar_key);

    if let (Some(tr), Some(br)) = (tab_rect, bar_rect) {
        let dx = tr[0] - br[0];
        let dy = tr[1] - br[1];
        let mut pill = rune::el()
            .key(pill_key)
            .pin(Some(dx), Some(dy), None, None)
            .size(tr[2], tr[3])
            .radius(16.0)
            .continuous_corners()
            .fill(pal.accent);
        pill = if instant {
            pill.frame_motion(rune::Anim::INSTANT).transition(rune::Transition::none())
        } else {
            pill.motion(Spring::new(0.3, 0.0))
        };
        let _ = (bar_inner_x, bar_inner_y);
        bar = bar.child(pill);
    }

    let cb_sel = std::sync::Arc::new(on_select);
    for (i, (label, icon_el)) in items.iter().enumerate() {
        let cb_sel = cb_sel.clone();
        let is_active = i == active;
        let fg = if is_active {
            pal.accent_fg
        } else if pal.dark {
            rgba(255, 255, 255, 0.8)
        } else {
            rgba(0, 0, 0, 0.75)
        };
        let hover_bg = if is_active { Color::TRANSPARENT } else { pal.accent.alpha(0.3) };

        let mut item = row()
            .key(format!("{id}-tab-{i}"))
            .px(16.0)
            .py(8.0)
            .radius(16.0)
            .continuous_corners()
            .items_center()
            .gap(8.0)
            .fill(Color::TRANSPARENT)
            .hover(hover_bg);
        item = if instant {
            item.instant_changes()
        } else {
            item.motion(Spring::new(0.2, 0.0))
        };
        item = item.on_press(move |s: &mut AppState, tx: &mut Tx| cb_sel(s, i, tx));

        if let Some(ic) = icon_el {
            item = item.child(ic.clone());
        }
        item = item.child(text(*label).font(ts(14.0, if is_active { 600.0 } else { 500.0 })).color(fg));
        bar = bar.child(item);
    }

    bar
}
