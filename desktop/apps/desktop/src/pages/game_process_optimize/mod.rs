//! 1:1 Rune port of `src/pages/GameProcessOptimizePage.tsx` (route `/optimize/game-process-optimize`).

mod actions;
mod cards;
mod model;

use std::collections::{HashMap, HashSet};

use rune::{col, row, text, El, TextEdit, Tx};

use model::{
    FilterGameEntry, GameAutoStatus, GameOptimizeConfig, RunningProcessInfo,
};

use crate::icons;
use crate::pages::system_optimizer::common as c;
use crate::state::AppState;
use crate::theme::{hex, ts, R_3XL};
use crate::widgets;

pub struct State {
    pub mounted: bool,
    pub gen: u64,
    pub configs: Vec<GameOptimizeConfig>,
    pub auto_statuses: HashMap<String, GameAutoStatus>,
    pub is_admin: bool,
    pub core_count: usize,
    pub affinity_busy: HashSet<String>,
    pub topology_has_e_cores: bool,
    pub topology_default_mask: u64,
    pub core_open: bool,
    pub core_target: Option<String>,
    pub core_selected: Vec<u32>,
    pub proc_open: bool,
    pub processes: Vec<RunningProcessInfo>,
    pub proc_query_edit: TextEdit,
    pub process_icons: HashMap<String, String>,
    pub icon_attempted: HashSet<String>,
    pub icon_inflight: bool,
    pub filter_open: bool,
    pub filter_games: Vec<FilterGameEntry>,
    pub filter_query_edit: TextEdit,
    pub last_auto: HashMap<String, bool>,
    pub auto_status_inflight: bool,
    pub next_status_poll_at: f64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            mounted: false,
            gen: 0,
            configs: Vec::new(),
            auto_statuses: HashMap::new(),
            is_admin: true,
            core_count: 4,
            affinity_busy: HashSet::new(),
            topology_has_e_cores: false,
            topology_default_mask: 0,
            core_open: false,
            core_target: None,
            core_selected: Vec::new(),
            proc_open: false,
            processes: Vec::new(),
            proc_query_edit: TextEdit::default(),
            process_icons: HashMap::new(),
            icon_attempted: HashSet::new(),
            icon_inflight: false,
            filter_open: false,
            filter_games: Vec::new(),
            filter_query_edit: TextEdit::default(),
            last_auto: HashMap::new(),
            auto_status_inflight: false,
            next_status_poll_at: 0.0,
        }
    }
}

fn add_entry_card(
    key: &str,
    title: String,
    desc: String,
    ic: &'static rune::Icon,
    s: &AppState,
    on_press: fn(&mut AppState),
) -> El {
    let pal = s.pal();
    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) };
    let inner = row()
        .w_full()
        .gap(12.0)
        .items_center()
        .child(
            row()
                .size(40.0, 40.0)
                .radius(16.0)
                .continuous_corners()
                .fill(pal.accent.alpha(0.082))
                .center()
                .child(rune::icon(ic, 20.0).color(pal.accent)),
        )
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(text(title).font(ts(14.0, 700.0)).color(heading_color).wrap())
                .child(text(desc).font(ts(12.0, 400.0)).color(hex(0x718096)).wrap()),
        );

    let clickable = col()
        .key(key)
        .w_full()
        .padding(16.0)
        .fill(rune::Color::TRANSPARENT)
        .hover(pal.accent.alpha(0.06))
        .radius(48.0).continuous_corners()
        .on_press(move |s: &mut AppState, _tx: &mut Tx| on_press(s))
        .child(inner);

    if s.glass_on {
        widgets::liquid_glass_card(clickable, s, widgets::GlassCardOpts { radius: R_3XL, ..Default::default() })
    } else {
        clickable
            .radius(R_3XL)
            .continuous_corners()
            .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
            .hover(pal.solid_accent_tint(0.06))
            .border(1.0, pal.solid_card_border())
    }
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.game_process_optimize;
    let vw = cx.window_width();

    if st.icon_inflight {
        c::keep_spinning(cx);
    }

    // Add entry cards (3 columns on md+)
    let entry_cards = vec![
        add_entry_card(
            "exe",
            c::t("gameProcessOptimize.fromExe"),
            c::t("gameProcessOptimize.fromExeDesc"),
            &icons::FileSearch,
            s,
            actions::add_from_exe,
        ),
        add_entry_card(
            "proc",
            c::t("gameProcessOptimize.fromProcess"),
            c::t("gameProcessOptimize.fromProcessDesc"),
            &icons::MonitorCog,
            s,
            actions::open_proc_picker,
        ),
        add_entry_card(
            "filter",
            c::t("gameProcessOptimize.fromFilterList"),
            c::t("gameProcessOptimize.fromFilterListDesc"),
            &icons::ListFilter,
            s,
            actions::open_filter_picker,
        ),
    ];
    let add_grid = col()
        .w_full()
        .mb(24.0)
        .child(c::simple_grid(entry_cards, if vw >= 768.0 { 3 } else { 1 }, 16.0));

    let body: El = if st.configs.is_empty() {
        widgets::liquid_glass_card(
            col()
                .w_full()
                .padding(40.0)
                .items_center()
                .gap(8.0)
                .child(rune::icon(&icons::Gamepad2, 32.0).color(hex(0x718096)))
                .child(text(c::t("gameProcessOptimize.emptyTitle")).font(ts(16.0, 700.0)).color(if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) }))
                .child(text(c::t("gameProcessOptimize.emptyDesc")).font(ts(14.0, 400.0)).color(hex(0x718096)).wrap()),
            s,
            widgets::GlassCardOpts { radius: R_3XL, is_dashed: true, ..Default::default() },
        )
    } else {
        let cards: Vec<El> = st.configs.iter().map(|g| cards::game_card(g, s)).collect();
        c::simple_grid(cards, 2, 20.0)
    };

    let mut root = col()
        .w_full()
        .min_w(0.0)
        .pt(32.0)
        .pb(32.0)
        .key("game-process-opt-page-root")
        .on_mount(|s: &mut AppState, _tx: &mut Tx| actions::mount_page(s))
        .on_unmount(|s: &mut AppState, _tx: &mut Tx| {
            s.pages.game_process_optimize.mounted = false;
        })
        .child(widgets::page_header(&c::t("gameProcessOptimize.title"), None, true, s))
        .child(add_grid)
        .child(body);

    for ov in cards::overlays(s, cx) {
        root = root.child(ov);
    }
    root
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    actions::poll_inner(s, now, tx)
}
