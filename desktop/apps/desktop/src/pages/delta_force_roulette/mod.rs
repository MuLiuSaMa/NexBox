//! 1:1 Rune port of `src/pages/DeltaForceRoulettePage.tsx`.

pub mod data;

use std::collections::HashMap;
use std::hash::{Hash, Hasher};
use std::time::Duration;

use rune::{col, el, icon, row, text, Align, Color, Cx, El, SurfaceFit, Tx};
use serde_json::json;

use crate::icons;
use crate::i18n::t;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_LG, R_MD, R_SM};
use crate::widgets::liquid_glass_card;
use crate::widgets::{page_header_mb, GlassCardOpts};

use crate::pages::delta_force::controls::{accent_contrast, tr, BtnSz, DButton};
use crate::pages::delta_force::surface::result_card_shell;
use data::{GearItem, MapItem, WeaponItem, ARMORS, HELMETS, MAPS, OPERATORS, TASKS, WEAPONS};

// ── Random helpers ──

fn rng_next(state: &mut u64) -> u64 {
    let mut x = *state;
    if x == 0 {
        x = 0x9E3779B97F4A7C15;
    }
    x ^= x >> 12;
    x ^= x << 25;
    x ^= x >> 27;
    *state = x;
    x.wrapping_mul(0x2545F4914F6CDD1D)
}

fn pick_idx(len: usize, rng: &mut u64) -> usize {
    if len == 0 {
        return 0;
    }
    (rng_next(rng) % (len as u64)) as usize
}

fn is_classified_difficulty(d: &str) -> bool {
    d == "绝密" || d == "永夜"
}

fn is_normal_difficulty(d: &str) -> bool {
    d == "常规"
}

const NORMAL_MAX_PROTECT: i32 = 5;
const NORMAL_MAX_AMMO: i32 = 4;

fn is_pistol(w: &WeaponItem) -> bool {
    w.pic.contains("/1807")
}

fn filtered_helmets(difficulty: &str) -> Vec<GearItem> {
    HELMETS
        .iter()
        .copied()
        .filter(|h| !is_normal_difficulty(difficulty) || h.protect_level <= NORMAL_MAX_PROTECT)
        .collect()
}

fn filtered_armors(difficulty: &str) -> Vec<GearItem> {
    ARMORS
        .iter()
        .copied()
        .filter(|a| !is_normal_difficulty(difficulty) || a.protect_level <= NORMAL_MAX_PROTECT)
        .collect()
}

fn filtered_weapons(difficulty: &str) -> Vec<WeaponItem> {
    WEAPONS
        .iter()
        .copied()
        .filter(|w| !is_normal_difficulty(difficulty) || w.selected_ammo_grade <= NORMAL_MAX_AMMO)
        .collect()
}

fn pick_weapon_by_grade(list: &[WeaponItem], lucky: bool, unlucky: bool, rng: &mut u64) -> WeaponItem {
    if !lucky && !unlucky {
        return list[pick_idx(list.len(), rng)];
    }
    let mut sorted = list.to_vec();
    sorted.sort_by_key(|w| w.selected_ammo_grade);
    if sorted.is_empty() {
        return WEAPONS[0];
    }
    let band = (sorted.len() / 3).max(1);
    if lucky {
        let high = &sorted[sorted.len() - band.min(sorted.len())..];
        high[pick_idx(high.len(), rng)]
    } else {
        let low = &sorted[..band.min(sorted.len())];
        low[pick_idx(low.len(), rng)]
    }
}

// ── State ──

#[derive(Clone, Debug)]
pub struct RouletteResult {
    pub map: MapItem,
    pub operator_name: &'static str,
    pub operator_pic: &'static str,
    pub weapon: WeaponItem,
    pub helmet_name: &'static str,
    pub helmet_pic: &'static str,
    pub helmet_level: i32,
    pub armor_name: &'static str,
    pub armor_pic: &'static str,
    pub armor_level: i32,
    pub task: &'static str,
}

pub struct State {
    pub inited: bool,
    pub needs_init: bool,
    pub only_classified: bool,
    pub skip_animation: bool,
    pub no_pistol: bool,
    pub result: Option<RouletteResult>,
    pub spin_key: u64,
    pub spin_started_at: f64,
    pub last_view_now: f64,
    pub rng_state: u64,
    pub cached_images: HashMap<String, String>,
    pub pending_cache: HashMap<String, String>,
    pub cache_queue: Vec<String>,
}

impl Default for State {
    fn default() -> Self {
        let seed = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_nanos() as u64)
            .unwrap_or(0x123456789ABCDEF)
            ^ (std::process::id() as u64).wrapping_mul(0x9E3779B97F4A7C15);
        Self {
            inited: false,
            needs_init: true,
            only_classified: false,
            skip_animation: false,
            no_pistol: false,
            result: None,
            spin_key: 0,
            spin_started_at: 0.0,
            last_view_now: 0.0,
            rng_state: seed,
            cached_images: HashMap::new(),
            pending_cache: HashMap::new(),
            cache_queue: Vec::new(),
        }
    }
}

fn url_hash(u: &str) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    u.hash(&mut h);
    h.finish()
}

fn generate(s: &mut AppState, now_clock: f64) {
    let (only_classified, no_pistol) = {
        let st = &s.pages.delta_force_roulette;
        (st.only_classified, st.no_pistol)
    };

    let map_pool: Vec<MapItem> = MAPS
        .iter()
        .copied()
        .filter(|m| !only_classified || is_classified_difficulty(m.difficulty))
        .collect();
    let mut rng = s.pages.delta_force_roulette.rng_state;
    let map = map_pool[pick_idx(map_pool.len(), &mut rng)];

    let (helmets, armors, weap_pool) = (filtered_helmets(map.difficulty), filtered_armors(map.difficulty), filtered_weapons(map.difficulty));
    let (op_name, op_pic) = OPERATORS[pick_idx(OPERATORS.len(), &mut rng)];
    let helmet = helmets[pick_idx(helmets.len(), &mut rng)];
    let armor = armors[pick_idx(armors.len(), &mut rng)];

    let weapon_pool: Vec<WeaponItem> = weap_pool
        .into_iter()
        .filter(|w| !no_pistol || !is_pistol(w))
        .collect();
    let weapon = if weapon_pool.is_empty() {
        WEAPONS[0]
    } else {
        pick_weapon_by_grade(&weapon_pool, false, false, &mut rng)
    };
    let task = TASKS[pick_idx(TASKS.len(), &mut rng)];

    let res = RouletteResult {
        map,
        operator_name: op_name,
        operator_pic: op_pic,
        weapon,
        helmet_name: helmet.object_name,
        helmet_pic: helmet.pic,
        helmet_level: helmet.protect_level,
        armor_name: armor.object_name,
        armor_pic: armor.pic,
        armor_level: armor.protect_level,
        task,
    };

    {
        let st = &mut s.pages.delta_force_roulette;
        st.rng_state = rng;
        st.result = Some(res.clone());
        st.spin_key = st.spin_key.wrapping_add(1);
        st.spin_started_at = now_clock;
    }

    // Pre-cache images like `useRouletteImage` -> `cache_delta_image` for visible cells.
    let urls = [
        res.map.pic,
        res.weapon.pic,
        res.operator_pic,
        res.helmet_pic,
        res.armor_pic,
        res.weapon.ammo_pic,
    ];
    for u in urls {
        if !u.is_empty() {
            queue_image_cache(s, u);
        }
    }
}

fn queue_image_cache(s: &mut AppState, url: &str) {
    let st = &mut s.pages.delta_force_roulette;
    if st.cached_images.contains_key(url) || st.pending_cache.values().any(|u| u == url) {
        return;
    }
    if !st.cache_queue.iter().any(|u| u == url) {
        st.cache_queue.push(url.to_string());
    }
}

fn effective_src<'a>(st: &'a State, url: &'a str) -> &'a str {
    st.cached_images.get(url).map(|s| s.as_str()).unwrap_or(url)
}

// ── SlotScroller ──

#[allow(clippy::too_many_arguments)]
fn slot_scroller(
    key: &str,
    urls: &[String],
    winner_url: &str,
    slot_w: f32,
    height: f32,
    fit: SurfaceFit,
    delay_prop: f32,
    instant: bool,
    fill: bool,
    st: &State,
    cx: &Cx<AppState>,
) -> El {
    const ROLL: usize = 6;
    let winner_index = urls.iter().position(|u| u == winner_url).unwrap_or(0);
    let candidates: Vec<&str> = urls.iter().map(|s| s.as_str()).filter(|u| *u != winner_url).collect();
    let mut decor: Vec<&str> = Vec::new();
    if !candidates.is_empty() {
        let mut k = 0usize;
        while decor.len() < ROLL {
            decor.push(candidates[(winner_index + k) % candidates.len()]);
            k += 1;
        }
    }
    let mut cells: Vec<&str> = decor;
    cells.push(winner_url);

    let measured_w = cx.layout_size(key).map(|sz| sz[0]).unwrap_or(0.0);
    let eff_slot = if fill {
        if measured_w > 0.0 { measured_w } else { slot_w }
    } else {
        slot_w
    };
    let cell_w = if fill {
        if measured_w > 0.0 { measured_w } else { slot_w }
    } else {
        slot_w
    };

    let target = -(ROLL as f32 * eff_slot);
    let offset_x = if instant {
        target
    } else {
        // React `startT = performance.now() + delay` adds delay in ms; duration = 1200ms.
        let elapsed_ms = (st.last_view_now.max(st.spin_started_at) - st.spin_started_at) * 1000.0;
        let start_offset_ms = delay_prop as f64;
        let t = ((elapsed_ms - start_offset_ms) / 1200.0).clamp(0.0, 1.0);
        let eased = 1.0 - (1.0 - t).powi(3);
        target * eased as f32
    };

    let mut strip = row().w(cell_w * cells.len() as f32).h(height);
    for (i, u) in cells.iter().enumerate() {
        let src = effective_src(st, u);
        let px = crate::images::ImgCache::global().and_then(|c| c.resolve(src, cell_w.max(height)));
        let mut cell = el().w(cell_w).h(height).shrink_by(0.0).center();
        if let Some(px) = px {
            cell = cell.child(el().w(cell_w).h(height).pixels_fit(&px, fit));
        }
        strip = strip.child(cell.key(format!("{key}-cell-{i}")));
    }

    let mut outer = col()
        .key(key.to_string())
        .h(height)
        .radius(R_LG)
        .continuous_corners()
        .fill(rgba(0, 0, 0, 0.08))
        .clip_rounded(R_LG);
    outer = if fill { outer.w_full() } else { outer.w(slot_w) };

    outer.child(strip.pin(Some(offset_x), Some(0.0), None, None))
}

fn level_badge(text_s: &str, level: i32, s: &AppState) -> El {
    let pal = s.pal();
    let high = level >= 5;
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };
    let bg = if high { pal.accent } else { Color::TRANSPARENT };
    let fg = if high { Color::WHITE } else { sub_text };
    let bc = if high { pal.accent } else { fg };
    row()
        .px(4.0)
        .radius(R_SM).continuous_corners()
        .fill(bg)
        .border(1.0, bc)
        .border_layout()
        .items_center()
        .child(text(text_s.to_string()).font(ts(12.0, 700.0)).color(fg))
}

fn checkbox_opt(key: &str, label: String, checked: bool, s: &AppState, field_sel: u8) -> El {
    let pal = s.pal();
    let box_bg = if checked { pal.accent } else { Color::TRANSPARENT };
    let box_bc = if checked { pal.accent } else if pal.dark { rgba(255, 255, 255, 0.24) } else { hex(0xCBD5E0) };
    let label_color = if checked { pal.accent } else { pal.text };

    let mut control = row()
        .size(20.0, 20.0)
        .radius(6.0)
        .continuous_corners()
        .border(2.0, box_bc)
        .border_layout()
        .fill(box_bg)
        .center();
    if checked {
        control = control.child(icon(&icons::Check, 13.0).color(Color::WHITE));
    }

    row()
        .key(key.to_string())
        .items_center()
        .on_press(move |s: &mut AppState, _: &mut Tx| {
            let st = &mut s.pages.delta_force_roulette;
            match field_sel {
                0 => st.only_classified = !st.only_classified,
                1 => st.skip_animation = !st.skip_animation,
                _ => st.no_pistol = !st.no_pistol,
            }
        })
        .child(control)
        .child(
            text(label)
                .font(ts_lh(14.0, 400.0, 14.0 * 1.4))
                .color(label_color)
                .ml(10.0),
        )
}

fn skeleton_bar(frac_w: f32, s: &AppState) -> El {
    let pal = s.pal();
    el()
        .w_frac(frac_w)
        .h(16.0)
        .radius(R_MD).continuous_corners()
        .fill(if pal.dark { rgba(255, 255, 255, 0.10) } else { rgba(0, 0, 0, 0.08) })
}

fn skeleton_qbox(w_full: bool, size: f32, h: f32) -> El {
    let q = text("?").font(ts(48.0, 700.0)).color(rgba(255, 255, 255, 0.36));
    let b = col()
        .h(h)
        .radius(R_LG)
        .continuous_corners()
        .fill(rgba(0, 0, 0, 0.08))
        .center()
        .child(q);
    if w_full { b.w_full() } else { b.w(size) }
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.delta_force_roulette;
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };
    let sub_text = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };

    let header = page_header_mb(&tr("deltaForce.roulette.title", "三角洲随机装备"), None, true, 24.0, s);

    let check_row = row()
        .w_full()
        .flex_wrap()
        .items_center()
        .gap(24.0)
        .child(checkbox_opt(
            "rl-only-classified",
            tr("deltaForce.roulette.onlyClassified", "只玩绝密"),
            st.only_classified,
            s,
            0,
        ))
        .child(checkbox_opt(
            "rl-skip-anim",
            tr("deltaForce.roulette.skipAnimation", "跳过动画"),
            st.skip_animation,
            s,
            1,
        ))
        .child(checkbox_opt(
            "rl-no-pistol",
            tr("deltaForce.roulette.noPistol", "不要手枪"),
            st.no_pistol,
            s,
            2,
        ));

    let task_text = st.result.as_ref().map(|r| r.task).unwrap_or("?");
    let gen_btn = DButton::accent(t("deltaForce.roulette.generate"))
        .size(BtnSz::Md)
        .icon_left(icon(&icons::Dices, 16.0).color(accent_contrast(pal.accent)))
        .build(s, |s: &mut AppState, tx: &mut Tx| generate(s, tx.clock()));

    let task_row = row()
        .w_full()
        .flex_wrap()
        .items_center()
        .justify_between()
        .gap(8.0)
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(icon(&icons::Target, 16.0).color(pal.accent))
                .child(text(t("deltaForce.roulette.specialTask")).font(ts(14.0, 600.0)).color(text_color))
                .child(text(task_text).font(ts(16.0, 400.0)).color(if st.result.is_some() { text_color } else { sub_text })),
        )
        .child(gen_btn);

    let controls_inner = col()
        .w_full()
        .items_stretch()
        .gap(16.0)
        .child(check_row)
        .child(task_row);
    let controls_card = liquid_glass_card(controls_inner.padding(20.0), s, GlassCardOpts::default())
        .w_full()
        .mb(24.0);

    let md_up = cx.window_size().0 >= 768.0;

    let results: El = if let Some(res) = &st.result {
        // Pools consistent with React lines 352-361
        let pool_helmets = filtered_helmets(res.map.difficulty);
        let pool_armors = filtered_armors(res.map.difficulty);
        let pool_weapons = filtered_weapons(res.map.difficulty);

        let map_pool: Vec<String> = MAPS
            .iter()
            .filter(|m| !st.only_classified || is_classified_difficulty(m.difficulty))
            .map(|m| m.pic.to_string())
            .collect();
        let weapon_pool_urls: Vec<String> = pool_weapons
            .iter()
            .filter(|w| !st.no_pistol || !is_pistol(w))
            .map(|w| w.pic.to_string())
            .collect();
        let op_pool: Vec<String> = OPERATORS.iter().map(|(_, p)| p.to_string()).collect();
        let helmet_pool: Vec<String> = pool_helmets.iter().map(|h| h.pic.to_string()).collect();
        let armor_pool: Vec<String> = pool_armors.iter().map(|a| a.pic.to_string()).collect();

        let map_card = result_card_shell(
            icon(&icons::Map, 18.0).color(text_color),
            &t("deltaForce.roulette.map"),
            col()
                .w_full()
                .items_stretch()
                .gap(12.0)
                .child(slot_scroller(
                    "rl-slot-map",
                    &map_pool,
                    res.map.pic,
                    112.0,
                    180.0,
                    SurfaceFit::Fill,
                    0.0,
                    st.skip_animation,
                    true,
                    st,
                    cx,
                ))
                .child(text(res.map.map).font(ts(16.0, 600.0)).color(text_color))
                .child(row().w_full().items_start().child(level_badge(res.map.difficulty, 6, s))),
            s,
        );

        let ammo_thumb: El = if !res.weapon.ammo_pic.is_empty() {
            let src = effective_src(st, res.weapon.ammo_pic);
            let px = crate::images::ImgCache::global().and_then(|c| c.resolve(src, 24.0));
            let mut b = col()
                .size(28.0, 28.0)
                .radius(R_MD)
                .continuous_corners()
                .padding(2.0)
                .fill(rgba(0, 0, 0, 0.24))
                .clip_rounded(R_MD)
                .items_center()
                .justify_center();
            if let Some(px) = px {
                b = b.child(el().w_full().h_full().pixels_fit(&px, SurfaceFit::Fit));
            }
            b
        } else {
            col().size(0.0, 0.0)
        };

        let mut ammo_group = row().items_center().gap(4.0);
        if !res.weapon.ammo_pic.is_empty() {
            ammo_group = ammo_group.child(ammo_thumb).child(level_badge(
                &format!("{} {}", t("deltaForce.roulette.ammoGrade"), res.weapon.selected_ammo_grade),
                res.weapon.selected_ammo_grade,
                s,
            ));
        }

        let weapon_badges = row()
            .w_full()
            .flex_wrap()
            .items_center()
            .gap(8.0)
            .child(ammo_group)
            .child(
                text(format!("{} · {}", res.weapon.caliber, res.weapon.fire_mode))
                    .font(ts(14.0, 400.0))
                    .color(sub_text),
            );

        let weapon_card = result_card_shell(
            icon(&icons::Crosshair, 18.0).color(text_color),
            &t("deltaForce.roulette.weapon"),
            col()
                .w_full()
                .items_stretch()
                .gap(12.0)
                .child(slot_scroller(
                    "rl-slot-weapon",
                    &weapon_pool_urls,
                    res.weapon.pic,
                    112.0,
                    180.0,
                    SurfaceFit::Fill,
                    0.06,
                    st.skip_animation,
                    true,
                    st,
                    cx,
                ))
                .child(text(res.weapon.object_name).font(ts(16.0, 600.0)).color(text_color))
                .child(weapon_badges),
            s,
        );

        let top_grid = col()
            .w_full()
            .equal_columns(if md_up { 2 } else { 1 })
            .gap(16.0)
            .child(map_card)
            .child(weapon_card);

        let sub_items: [(&str, &'static rune::Icon, &str, &str, &str, Option<(String, i32)>, f32); 3] = [
            ("op", &icons::User, "deltaForce.roulette.operator", res.operator_pic, res.operator_name, None, 0.12),
            ("helmet", &icons::HardHat, "deltaForce.roulette.helmet", res.helmet_pic, res.helmet_name, Some((format!("{} 级", res.helmet_level), res.helmet_level)), 0.18),
            ("armor", &icons::Shield, "deltaForce.roulette.armor", res.armor_pic, res.armor_name, Some((format!("{} 级", res.armor_level), res.armor_level)), 0.24),
        ];

        let mut bottom_grid = col().w_full().equal_columns(if md_up { 3 } else { 1 }).gap(16.0);
        for (k, ic, label_key, pic, name, badge, delay) in sub_items {
            let pool: Vec<String> = match k {
                "op" => op_pool.clone(),
                "helmet" => helmet_pool.clone(),
                _ => armor_pool.clone(),
            };
            let fit = if k == "op" { SurfaceFit::Fill } else { SurfaceFit::Fit };
            let mut inner = col()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(slot_scroller(
                    &format!("rl-slot-{k}"),
                    &pool,
                    pic,
                    140.0,
                    140.0,
                    fit,
                    delay,
                    st.skip_animation,
                    false,
                    st,
                    cx,
                ))
                .child(
                    text(name)
                        .font(ts(16.0, 600.0))
                        .color(text_color)
                        .align(Align::Center)
                        .wrap(),
                );
            if let Some((bt, lv)) = badge {
                inner = inner.child(level_badge(&bt, lv, s));
            }
            bottom_grid = bottom_grid.child(result_card_shell(
                icon(ic, 18.0).color(text_color),
                &t(label_key),
                inner,
                s,
            ));
        }

        col().w_full().items_stretch().gap(16.0).child(top_grid).child(bottom_grid)
    } else {
        let mut top_grid = col().w_full().equal_columns(if md_up { 2 } else { 1 }).gap(16.0);
        for n in 0..2 {
            let body = col()
                .w_full()
                .items_stretch()
                .gap(12.0)
                .child(skeleton_qbox(true, 0.0, 180.0))
                .child(skeleton_bar(0.6, s).mt(8.0))
                .child(skeleton_bar(0.3, s).mt(8.0));
            top_grid = top_grid.child(result_card_shell(
                el().size(18.0, 18.0).radius(R_SM).continuous_corners().fill(if pal.dark { rgba(255, 255, 255, 0.10) } else { rgba(0, 0, 0, 0.08) }),
                " ",
                body,
                s,
            ));
            let _ = n;
        }

        let mut bottom_grid = col().w_full().equal_columns(if md_up { 3 } else { 1 }).gap(16.0);
        for _ in 0..3 {
            let body = col()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(skeleton_qbox(false, 140.0, 140.0))
                .child(skeleton_bar(0.7, s))
                .child(skeleton_bar(0.4, s));
            bottom_grid = bottom_grid.child(result_card_shell(
                el().size(18.0, 18.0).radius(R_SM).continuous_corners().fill(if pal.dark { rgba(255, 255, 255, 0.10) } else { rgba(0, 0, 0, 0.08) }),
                " ",
                body,
                s,
            ));
        }

        col().w_full().items_stretch().gap(16.0).child(top_grid).child(bottom_grid)
    };

    col()
        .key("delta-force-roulette-root")
        .w_full()
        .pt(32.0)
        .pb(32.0)
        .on_mount(|s: &mut AppState, _: &mut Tx| {
            s.pages.delta_force_roulette.reset_mount();
        })
        .child(header)
        .child(controls_card)
        .child(results)
}

impl State {
    fn reset_mount(&mut self) {
        // Keep disk-cached image map (React `inflight`/browser cache persists), reset component state like remount.
        let cached = self.cached_images.clone();
        let last_now = self.last_view_now;
        *self = State::default();
        self.cached_images = cached;
        self.last_view_now = last_now;
    }
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;

    if !s.pages.delta_force_roulette.inited {
        s.pages.delta_force_roulette.inited = true;
        s.pages.delta_force_roulette.needs_init = false;
    }

    // Issue queued disk cache downloads via `cache_delta_image`.
    let queued: Vec<String> = {
        let st = &mut s.pages.delta_force_roulette;
        std::mem::take(&mut st.cache_queue)
    };
    for url in queued {
        let tag = format!("roulette.cache-img.{}", url_hash(&url));
        {
            let st = &mut s.pages.delta_force_roulette;
            st.pending_cache.insert(tag.clone(), url.clone());
        }
        crate::api::spawn_call(&tag, "cache_delta_image", json!({ "url": url }));
    }

    // Drain completed `cache_delta_image` results.
    let tags: Vec<String> = s.pages.delta_force_roulette.pending_cache.keys().cloned().collect();
    for tag in tags {
        if let Some(res) = s.take_query(&tag) {
            let url = s.pages.delta_force_roulette.pending_cache.remove(&tag).unwrap_or_default();
            if let Ok(v) = res {
                if let Some(path) = v.as_str().map(|s| s.to_string()).filter(|p| !p.is_empty()) {
                    s.pages.delta_force_roulette.cached_images.insert(url, path);
                }
            }
            changed = true;
        }
    }

    // Drive SlotScroller raf-like animation while rolling (one step per display frame).
    s.pages.delta_force_roulette.last_view_now = now;
    let rolling = {
        let st = &s.pages.delta_force_roulette;
        st.result.is_some() && !st.skip_animation && (now - st.spin_started_at) * 1000.0 < 1250.0
    };
    if rolling {
        tx.wake_after(Duration::ZERO);
        return true;
    }

    changed
}
