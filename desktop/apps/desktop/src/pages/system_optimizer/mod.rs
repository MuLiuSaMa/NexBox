//! 1:1 Rune port of `src/pages/SystemOptimizerPage.tsx` (route `/system-optimizer`).

pub(crate) mod common;
mod config;

use std::collections::{HashMap, HashSet};
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rune::{col, el, row, text, Color, El, Tx};
use serde_json::{json, Value};

use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, hex_str, rgba, ts, ts_lh, R_3XL};
use crate::ui::SelectOption;
use crate::widgets;

use self::config as cfgm;
use self::common as c;

const STORE_KEY: &str = "system_optimizer_states";
const NOTICE_KEY: &str = "system_optimizer_notice_agreed";
const NOTICE_COUNTDOWN_SECONDS: i32 = 5;
const TAG_SCOPE: &str = "system_optimizer";

static REG_TWEAKS_SYNC_ONCE: std::sync::Once = std::sync::Once::new();
static REG_TWEAKS_SYNC_PENDING: AtomicBool = AtomicBool::new(false);

pub struct State {
    pub mounted: bool,
    pub gen: u64,
    pub active_category: String,
    pub saved_states: HashMap<String, Value>,
    pub is_loading: bool,
    pub is_batch_optimizing: bool,
    pub is_scanning: bool,
    pub ext_scanning: bool,
    pub toggling_items: HashSet<String>,
    pub unavailable_items: HashSet<String>,
    pub show_notice: bool,
    pub notice_countdown: i32,
    pub notice_next_tick: f64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            mounted: false,
            gen: 0,
            active_category: "gaming".to_string(),
            saved_states: HashMap::new(),
            is_loading: true,
            is_batch_optimizing: false,
            is_scanning: false,
            ext_scanning: false,
            toggling_items: HashSet::new(),
            unavailable_items: HashSet::new(),
            show_notice: false,
            notice_countdown: NOTICE_COUNTDOWN_SECONDS,
            notice_next_tick: 0.0,
        }
    }
}

fn persist_states(states: &HashMap<String, Value>) {
    crate::api::write_setting(STORE_KEY, states);
}

fn read_saved_with_migration() -> HashMap<String, Value> {
    let mut saved = crate::api::read_setting::<HashMap<String, Value>>(STORE_KEY).unwrap_or_default();
    if let Some(legacy) = saved.remove("disableAppImpactTelemetryAgent") {
        let legacy_true = legacy == Value::Bool(true);
        let cur_true = saved.get("disableAppImpactTelemetry") == Some(&Value::Bool(true));
        saved.insert("disableAppImpactTelemetry".to_string(), Value::Bool(cur_true || legacy_true));
        crate::api::write_setting(STORE_KEY, &saved);
    }
    saved
}

fn start_manual_scan(s: &mut AppState) {
    if s.pages.system_optimizer.is_scanning {
        return;
    }
    let gen = s.pages.system_optimizer.gen;
    s.pages.system_optimizer.is_scanning = true;
    let (names, vendors) = cfgm::collect_scan_targets();
    c::spawn_gen(TAG_SCOPE, gen, "scan", async move {
        crate::api::call("scan_registry_tweaks", json!({ "names": names, "vendors": vendors })).await
    });
}

fn toggle_item(s: &mut AppState, item_id: &str, enable: bool) {
    let Some(item) = cfgm::find_item(item_id) else { return };
    {
        let st = &s.pages.system_optimizer;
        if st.toggling_items.contains(item_id) || st.unavailable_items.contains(item_id) {
            return;
        }
    }
    let reg_name = item.reg_name.clone();
    let vendor = item.vendor.clone().map(Value::String).unwrap_or(Value::Null);
    let prev = s.pages.system_optimizer.saved_states.get(item_id).cloned();
    let has_prev = prev.is_some();
    let gen = s.pages.system_optimizer.gen;
    let item_id_owned = item_id.to_string();

    {
        let st = &mut s.pages.system_optimizer;
        st.toggling_items.insert(item_id_owned.clone());
        st.saved_states.insert(item_id_owned.clone(), Value::Bool(enable));
    }

    c::spawn_gen(TAG_SCOPE, gen, "toggle", async move {
        let r = if enable {
            crate::api::call("apply_registry_tweak", json!({ "name": reg_name, "vendor": vendor })).await
        } else {
            crate::api::call("restore_registry_tweak", json!({ "name": reg_name, "vendor": vendor })).await
        };
        Ok(json!({ "id": item_id_owned, "enable": enable, "prev": prev, "has_prev": has_prev, "r": c::pack_res(r) }))
    });
}

fn select_item(s: &mut AppState, item_id: &str, value: &str) {
    let Some(item) = cfgm::find_item(item_id) else { return };
    if s.pages.system_optimizer.toggling_items.contains(item_id) {
        return;
    }
    let Some(opt) = item.options.iter().find(|o| o.value == value) else { return };
    let reg_name = opt.reg_name.clone();
    let vendor = item.vendor.clone().map(Value::String).unwrap_or(Value::Null);
    let prev = s.pages.system_optimizer.saved_states.get(item_id).cloned();
    let has_prev = prev.is_some();
    let gen = s.pages.system_optimizer.gen;
    let item_id_owned = item_id.to_string();
    let value_owned = value.to_string();

    {
        let st = &mut s.pages.system_optimizer;
        st.toggling_items.insert(item_id_owned.clone());
        st.saved_states.insert(item_id_owned.clone(), Value::String(value_owned.clone()));
    }

    c::spawn_gen(TAG_SCOPE, gen, "select", async move {
        let r = crate::api::call("apply_registry_tweak", json!({ "name": reg_name, "vendor": vendor })).await;
        Ok(json!({ "id": item_id_owned, "value": value_owned, "prev": prev, "has_prev": has_prev, "r": c::pack_res(r) }))
    });
}

fn start_batch_enable(s: &mut AppState, mode: u8) {
    if s.pages.system_optimizer.is_batch_optimizing {
        return;
    }
    let (levels, label_key): (&[&str], &str) = match mode {
        0 => (&["low"], "systemOptimizer.safeEnable"),
        1 => (&["low", "medium"], "systemOptimizer.enhancedEnable"),
        _ => (&["low", "medium", "high"], "systemOptimizer.batchEnable"),
    };

    let mut names = Vec::new();
    let mut vendors = Vec::new();
    let mut updates: Vec<(String, Value)> = Vec::new();
    for item in &cfgm::cfg().items {
        if !levels.contains(&item.risk.as_str()) {
            continue;
        }
        if item.item_type == "select" {
            let def_opt = item.options.iter().find(|opt| Some(opt.value.as_str()) == item.default_select_value.as_deref());
            names.push(def_opt.map(|o| o.reg_name.clone()).unwrap_or_else(|| item.reg_name.clone()));
            updates.push((item.id.clone(), Value::String(item.default_select_value.clone().unwrap_or_default())));
        } else {
            names.push(item.reg_name.clone());
            updates.push((item.id.clone(), Value::Bool(true)));
        }
        vendors.push(item.vendor.clone().unwrap_or_default());
    }

    let gen = s.pages.system_optimizer.gen;
    s.pages.system_optimizer.is_batch_optimizing = true;
    c::spawn_gen(TAG_SCOPE, gen, "batch", async move {
        let r = crate::api::call("batch_apply_registry_tweaks", json!({ "names": names, "vendors": vendors })).await;
        Ok(json!({ "label_key": label_key, "updates": updates, "r": c::pack_res(r) }))
    });
}

fn start_batch_disable(s: &mut AppState) {
    if s.pages.system_optimizer.is_batch_optimizing {
        return;
    }
    let gen = s.pages.system_optimizer.gen;
    s.pages.system_optimizer.is_batch_optimizing = true;
    let names: Vec<String> = cfgm::cfg().items.iter().map(|i| i.reg_name.clone()).collect();
    let vendors: Vec<String> = cfgm::cfg().items.iter().map(|i| i.vendor.clone().unwrap_or_default()).collect();
    c::spawn_gen(TAG_SCOPE, gen, "batch_disable", async move {
        crate::api::call("batch_restore_registry_tweaks", json!({ "names": names, "vendors": vendors })).await
    });
}

fn mount_page(s: &mut AppState) {
    let next_gen = s.pages.system_optimizer.gen.wrapping_add(1).max(1);
    let notice_agreed = crate::api::read_setting::<bool>(NOTICE_KEY).unwrap_or(false);
    let saved = read_saved_with_migration();

    let now_s = s.now;
    s.pages.system_optimizer = State {
        mounted: true,
        gen: next_gen,
        show_notice: !notice_agreed,
        notice_countdown: NOTICE_COUNTDOWN_SECONDS,
        notice_next_tick: now_s + 1.0,
        ..Default::default()
    };

    let (names, vendors) = cfgm::collect_scan_targets();
    c::spawn_gen(TAG_SCOPE, next_gen, "init", async move {
        let t0 = Instant::now();
        let scan_r = crate::api::call("scan_registry_tweaks", json!({ "names": names, "vendors": vendors })).await;
        let elapsed_ms = t0.elapsed().as_millis();
        if elapsed_ms < 400 {
            tokio::time::sleep(Duration::from_millis((400 - elapsed_ms) as u64)).await;
        }
        Ok(json!({ "saved": saved, "scan": c::pack_res(scan_r) }))
    });
}

fn optimize_card(item: &cfgm::OptItem, s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.system_optimizer;
    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) };
    let sub_text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let card_bg = if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) };
    let card_border = pal.solid_card_border();

    let is_select = item.item_type == "select";
    let is_toggling = st.toggling_items.contains(&item.id);
    let available = !st.unavailable_items.contains(&item.id);
    let state_val = st.saved_states.get(&item.id);
    let is_optimized = state_val.map(|v| v == &Value::Bool(true)).unwrap_or(false);

    let icon_color = hex_str(&item.color);
    let icon_static: &'static rune::Icon = icons::by_name(&item.icon).unwrap_or(&icons::Zap);

    let risk_scheme = match item.risk.as_str() {
        "low" => "green",
        "medium" => "orange",
        _ => "red",
    };
    let risk_label = c::t(&format!("systemOptimizer.risk.{}", item.risk));

    let title_row = row()
        .gap(8.0)
        .items_center()
        .flex_wrap()
        .child(text(c::t(&item.title_key)).font(ts(14.0, 700.0)).color(heading_color).truncate())
        .child(c::badge_subtle(&risk_label, risk_scheme, pal.dark, 9.0, 6.0, 0.0, 999.0, true));

    let desc_text = if available { c::t(&item.desc_key) } else { c::t("systemOptimizer.vendorUnavailable") };
    let text_col = col()
        .grow(1.0)
        .min_w(0.0)
        .child(title_row)
        .child(text(desc_text).font(ts(12.0, 400.0)).color(sub_text_color).wrap().max_lines(2).mt(2.0));

    let left = row()
        .gap(12.0)
        .items_center()
        .grow(1.0)
        .min_w(0.0)
        .child(
            row()
                .size(40.0, 40.0)
                .radius(16.0)
                .continuous_corners()
                .fill(icon_color.alpha(0.1255))
                .center()
                .child(rune::icon(icon_static, 20.0).color(icon_color)),
        )
        .child(text_col);

    let right_control: El = if is_select {
        let select_value = match state_val {
            Some(Value::String(sv)) => sv.clone(),
            _ => item.default_select_value.clone().unwrap_or_default(),
        };
        let opts: Vec<SelectOption> = item.options.iter().map(|o| SelectOption::new(o.value.clone(), c::t(&o.label_key))).collect();
        let id_sel = item.id.clone();
        let sel_el = c::custom_select_ph(
            &format!("so-sel-{}", item.id),
            &select_value,
            "",
            &opts,
            140.0,
            s,
            move |s: &mut AppState, v: String, _tx: &mut Tx| select_item(s, &id_sel, &v),
        );
        let mut wrap = col().self_start().child(sel_el);
        if is_toggling {
            wrap = wrap.inert().opacity(0.5);
        }
        wrap
    } else {
        let id_tog = item.id.clone();
        let sw = crate::ui::theme_switch(&format!("so-sw-{}", item.id), is_optimized, s, move |s: &mut AppState, v: bool, _tx: &mut Tx| {
            toggle_item(s, &id_tog, v);
        });
        let mut wrap = col().child(sw);
        if is_toggling || !available {
            wrap = wrap.inert().opacity(0.4);
        }
        wrap
    };

    let (box_bg, box_border) = if s.glass_on {
        (
            if pal.dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.25) },
            if pal.dark { rgba(255, 255, 255, 0.1) } else { rgba(255, 255, 255, 0.2) },
        )
    } else {
        (card_bg, card_border)
    };

    row()
        .w_full()
        .padding(16.0)
        .radius(R_3XL)
        .continuous_corners()
        .fill(box_bg)
        .border(1.0, box_border)
        .justify_between()
        .items_center()
        .gap(12.0)
        .child(left)
        .child(right_control)
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.system_optimizer;
    let vw = cx.window_width();

    if st.is_loading || st.is_scanning || st.is_batch_optimizing {
        c::keep_spinning(cx);
    }

    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) };
    let sub_text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let card_bg = if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) };
    let card_border = pal.solid_card_border();
    let contrast = c::contrast_for(pal.accent);
    let hover_bg = c::hover_bg_false(s);

    let card_content: El = if st.is_loading {
        col()
            .w_full()
            .min_h(360.0)
            .items_center()
            .justify_center()
            .gap(16.0)
            .child(c::spinner_thick(48.0, pal.accent, 3.0, crate::ui::spin_angle(s.now, 0.9)))
            .child(text(c::t("systemOptimizer.loading")).font(ts(14.0, 400.0)).color(sub_text_color))
    } else {
        // Header action buttons
        let accent_outline = |label: &str, loading_text: &str| {
            c::BtnSpec::new(label.to_string(), &pal)
                .size_sm()
                .bg(if s.glass_on { pal.glass_btn_bg } else { pal.solid_btn_bg() })
                .fg(pal.accent)
                .hover_bg(if s.glass_on { hover_bg } else { pal.solid_accent_tint(0.2) })
                .border_color(pal.accent)
                .loading_text(loading_text.to_string())
        };

        let scan_btn = accent_outline(&c::t("systemOptimizer.scanStatus"), &c::t("systemOptimizer.scanning"))
            .icon(rune::icon(&icons::RefreshCw, 16.0).color(pal.accent))
            .loading(st.is_scanning)
            .build(s, |s: &mut AppState, _tx: &mut Tx| start_manual_scan(s));

        let safe_btn = c::BtnSpec::from_scheme(c::t("systemOptimizer.safeEnable"), &pal, s.glass_on, "green", "outline")
            .size_sm()
            .loading(st.is_batch_optimizing)
            .loading_text(c::t("systemOptimizer.optimizing"))
            .build(s, |s: &mut AppState, _tx: &mut Tx| start_batch_enable(s, 0));

        let enh_btn = c::BtnSpec::from_scheme(c::t("systemOptimizer.enhancedEnable"), &pal, s.glass_on, "orange", "outline")
            .size_sm()
            .loading(st.is_batch_optimizing)
            .loading_text(c::t("systemOptimizer.optimizing"))
            .build(s, |s: &mut AppState, _tx: &mut Tx| start_batch_enable(s, 1));

        let batch_btn = c::BtnSpec::new(c::t("systemOptimizer.batchEnable"), &pal)
            .size_sm()
            .bg(pal.accent)
            .fg(contrast)
            .hover_bg(pal.accent)
            .loading(st.is_batch_optimizing)
            .loading_text(c::t("systemOptimizer.optimizing"))
            .build(s, |s: &mut AppState, _tx: &mut Tx| start_batch_enable(s, 2));

        let disable_btn = accent_outline(&c::t("systemOptimizer.batchDisable"), &c::t("systemOptimizer.optimizing"))
            .loading(st.is_batch_optimizing)
            .build(s, |s: &mut AppState, _tx: &mut Tx| start_batch_disable(s));

        let actions_row = row()
            .gap(8.0)
            .flex_wrap()
            .items_center()
            .child(scan_btn)
            .child(safe_btn)
            .child(enh_btn)
            .child(batch_btn)
            .child(disable_btn);

        let title_el = crate::widgets::adaptive_page_title(
            text(c::t("systemOptimizer.pageTitle")).font(ts_lh(30.0, 700.0, 36.0)),
            s,
            heading_color,
        );

        let header_bar: El = if vw >= 768.0 {
            row().w_full().justify_between().items_center().gap(12.0).flex_wrap().child(title_el).child(actions_row)
        } else {
            col().w_full().items_start().gap(12.0).child(title_el).child(actions_row)
        };

        // Category pills (data-corner="round" -> standard round corners)
        let mut cat_bar = row().w_full().flex_wrap().gap(8.0);
        for cat in &cfgm::cfg().category_order {
            let is_active = st.active_category == *cat;
            let count = cfgm::cfg().by_category.get(cat).map(|v| v.len()).unwrap_or(0);
            let cat_label = c::t(&cfgm::category_label_key(cat));
            let btn_bg = if is_active { pal.accent } else if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() };
            let fg = if is_active { contrast } else { heading_color };
            let bubble_bg = if is_active { rgba(255, 255, 255, 0.25) } else { card_bg };
            let bubble_fg = if is_active { contrast } else { sub_text_color };
            let cat_owned = cat.clone();
            let pill_hover = if is_active { pal.accent } else if s.glass_on { hover_bg } else { pal.solid_btn_hover() };

            let pill = row()
                .h(32.0)
                .px(12.0)
                .radius(16.0).continuous_corners()
                .fill(btn_bg)
                .border(1.0, card_border)
                .items_center()
                .hover(pill_hover)
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.system_optimizer.active_category = cat_owned.clone();
                })
                .child(text(cat_label).font(ts(14.0, 500.0)).color(fg))
                .child(
                    row()
                        .ml(8.0)
                        .px(6.0)
                        .radius(999.0)
                        .fill(bubble_bg)
                        .items_center()
                        .child(text(count.to_string()).font(ts_lh(10.0, 400.0, 16.0)).color(bubble_fg)),
                );
            cat_bar = cat_bar.child(pill);
        }

        // Current category section
        let mut body = col().w_full().gap(24.0).child(header_bar).child(cat_bar);

        if let Some(indices) = cfgm::cfg().by_category.get(&st.active_category) {
            if !indices.is_empty() {
                let heading_row = row()
                    .w_full()
                    .items_center()
                    .mb(12.0)
                    .child(el().w(3.0).h(16.0).radius(1.5).fill(pal.accent))
                    .child(text(c::t(&cfgm::category_label_key(&st.active_category))).font(ts(16.0, 700.0)).color(heading_color).ml(9.0));

                let cards: Vec<El> = indices.iter().map(|&i| optimize_card(&cfgm::cfg().items[i], s)).collect();
                let grid = c::simple_grid(cards, if vw >= 768.0 { 2 } else { 1 }, 12.0);
                body = body.child(col().w_full().child(heading_row).child(grid));
            }
        }

        body
    };

    let outer_card = widgets::liquid_glass_card(
        col().w_full().padding(24.0).child(card_content),
        s,
        widgets::GlassCardOpts { radius: R_3XL, ..Default::default() },
    );

    let mut root = col()
        .w_full()
        .min_w(0.0)
        .pt(32.0)
        .key("system-optimizer-page-root")
        .on_mount(|s: &mut AppState, _tx: &mut Tx| mount_page(s))
        .on_unmount(|s: &mut AppState, _tx: &mut Tx| {
            s.pages.system_optimizer.mounted = false;
        })
        .child(outer_card);

    if !st.is_loading && st.show_notice {
        let label = if st.notice_countdown > 0 {
            format!("{} ({}s)", c::t("systemOptimizer.noticeAgree"), st.notice_countdown)
        } else {
            c::t("systemOptimizer.noticeAgree")
        };
        let agree_btn = c::BtnSpec::new(label, &pal)
            .bg(pal.accent)
            .fg(contrast)
            .hover_bg(pal.accent)
            .disabled(st.notice_countdown > 0)
            .build(s, |s: &mut AppState, _tx: &mut Tx| {
                if s.pages.system_optimizer.notice_countdown > 0 {
                    return;
                }
                crate::api::write_setting(NOTICE_KEY, &true);
                s.pages.system_optimizer.show_notice = false;
            });

        root = root.child(c::modal_ex(
            &c::t("systemOptimizer.noticeTitle"),
            text(c::t("systemOptimizer.noticeContent")).font(ts_lh(14.0, 400.0, 28.0)).color(sub_text_color).wrap(),
            Some(agree_btn),
            c::ModalExOpts {
                max_w: 448.0,
                radius: R_3XL,
                show_close: false,
                dismissable: false,
                title_fs: 18.0,
                title_fw: 600.0,
                ..Default::default()
            },
            s,
            |_: &mut AppState, _tx: &mut Tx| {},
        ));
    }

    root
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    REG_TWEAKS_SYNC_ONCE.call_once(|| {
        s.listen("registry-tweaks-changed", |_s: &mut AppState, _p: &Value| {
            REG_TWEAKS_SYNC_PENDING.store(true, Ordering::Relaxed);
        });
    });
    if !s.pages.system_optimizer.mounted {
        return false;
    }
    let mut changed = false;
    let gen = s.pages.system_optimizer.gen;

    for (sub, res) in c::drain_gen(TAG_SCOPE, gen) {
        match sub.as_str() {
            "init" => {
                let mut fallback_saved: HashMap<String, Value> = HashMap::new();
                let mut scan_ok: Option<Value> = None;
                if let Ok(env) = res {
                    if let Some(sv) = env.get("saved") {
                        fallback_saved = serde_json::from_value(sv.clone()).unwrap_or_default();
                    }
                    if let Some(sv) = env.get("scan") {
                        scan_ok = c::unpack_owned(sv).ok();
                    }
                }

                let st_ref_states: HashMap<String, Value> = if let Some(scan_v) = scan_ok {
                    let parsed = cfgm::parse_scan_results(&scan_v);
                    let (new_saved, _count, unavailable) = cfgm::build_scan_states(&parsed);
                    {
                        let st = &mut s.pages.system_optimizer;
                        st.unavailable_items = unavailable;
                    }
                    persist_states(&new_saved);
                    new_saved
                } else {
                    fallback_saved
                };

                s.pages.system_optimizer.saved_states = st_ref_states;
                s.pages.system_optimizer.is_loading = false;
                changed = true;
            }
            "scan" => {
                s.pages.system_optimizer.is_scanning = false;
                match res {
                    Ok(v) => {
                        let parsed = cfgm::parse_scan_results(&v);
                        let (new_saved, optimized_count, next_unavailable) = cfgm::build_scan_states(&parsed);
                        {
                            let st = &mut s.pages.system_optimizer;
                            st.saved_states = new_saved.clone();
                            st.unavailable_items = next_unavailable;
                        }
                        persist_states(&new_saved);
                        let desc = c::tf(
                            "systemOptimizer.scanResult",
                            &[("count", &optimized_count.to_string()), ("total", &cfgm::cfg().items.len().to_string())],
                        );
                        c::island_toast(s, "sparkles", "success", c::t("systemOptimizer.scanComplete"), Some(desc), 2500.0, Some(true));
                    }
                    Err(e) => {
                        c::island_toast(s, "sparkles", "error", c::t("systemOptimizer.scanError"), Some(e), 3000.0, Some(true));
                    }
                }
                changed = true;
            }
            "toggle" => {
                if let Ok(env) = res {
                    let id = env.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let enable = env.get("enable").and_then(|x| x.as_bool()).unwrap_or(false);
                    let has_prev = env.get("has_prev").and_then(|x| x.as_bool()).unwrap_or(false);
                    let prev = env.get("prev").cloned().unwrap_or(Value::Null);
                    s.pages.system_optimizer.toggling_items.remove(&id);

                    let outcome = env.get("r").map(c::unpack_owned).unwrap_or_else(|| Err("missing".to_string()));
                    match outcome {
                        Ok(_) => {
                            persist_states(&s.pages.system_optimizer.saved_states);
                            let title = c::t(if enable { "systemOptimizer.optimized" } else { "systemOptimizer.reverted" });
                            let desc = cfgm::find_item(&id).map(|it| c::t(&it.title_key));
                            c::island_toast(s, "sparkles", "success", title, desc, 2000.0, Some(true));
                        }
                        Err(e) => {
                            let st = &mut s.pages.system_optimizer;
                            if has_prev {
                                st.saved_states.insert(id, prev);
                            } else {
                                st.saved_states.remove(&id);
                            }
                            c::island_toast(s, "sparkles", "error", c::t("systemOptimizer.operationError"), Some(e), 3000.0, Some(true));
                        }
                    }
                    changed = true;
                }
            }
            "select" => {
                if let Ok(env) = res {
                    let id = env.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let has_prev = env.get("has_prev").and_then(|x| x.as_bool()).unwrap_or(false);
                    let prev = env.get("prev").cloned().unwrap_or(Value::Null);
                    s.pages.system_optimizer.toggling_items.remove(&id);

                    let outcome = env.get("r").map(c::unpack_owned).unwrap_or_else(|| Err("missing".to_string()));
                    match outcome {
                        Ok(_) => {
                            persist_states(&s.pages.system_optimizer.saved_states);
                            let desc = cfgm::find_item(&id).map(|it| c::t(&it.title_key));
                            c::island_toast(s, "sparkles", "success", c::t("systemOptimizer.optimized"), desc, 2000.0, Some(true));
                        }
                        Err(e) => {
                            let st = &mut s.pages.system_optimizer;
                            if has_prev {
                                st.saved_states.insert(id, prev);
                            } else {
                                st.saved_states.remove(&id);
                            }
                            c::island_toast(s, "sparkles", "error", c::t("systemOptimizer.operationError"), Some(e), 3000.0, Some(true));
                        }
                    }
                    changed = true;
                }
            }
            "batch" => {
                s.pages.system_optimizer.is_batch_optimizing = false;
                if let Ok(env) = res {
                    let label_key = env.get("label_key").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let outcome = env.get("r").map(c::unpack_owned).unwrap_or_else(|| Err("missing".to_string()));
                    match outcome {
                        Ok(_) => {
                            if let Some(updates) = env.get("updates").and_then(|u| serde_json::from_value::<Vec<(String, Value)>>(u.clone()).ok()) {
                                for (k, v) in updates {
                                    s.pages.system_optimizer.saved_states.insert(k, v);
                                }
                            }
                            persist_states(&s.pages.system_optimizer.saved_states);
                            c::island_toast(s, "sparkles", "success", c::t(&label_key), Some(c::t("systemOptimizer.batchDone")), 3000.0, Some(true));
                        }
                        Err(e) => {
                            c::island_toast(s, "sparkles", "error", c::t("systemOptimizer.batchError"), Some(e), 3000.0, Some(true));
                        }
                    }
                    changed = true;
                }
            }
            "batch_disable" => {
                s.pages.system_optimizer.is_batch_optimizing = false;
                match res {
                    Ok(_) => {
                        let mut new_saved: HashMap<String, Value> = HashMap::new();
                        for item in &cfgm::cfg().items {
                            if item.item_type == "select" {
                                new_saved.insert(item.id.clone(), Value::String(item.default_select_value.clone().unwrap_or_default()));
                            } else {
                                new_saved.insert(item.id.clone(), Value::Bool(false));
                            }
                        }
                        s.pages.system_optimizer.saved_states = new_saved.clone();
                        persist_states(&new_saved);
                        c::island_toast(s, "sparkles", "success", c::t("systemOptimizer.batchReverted"), None, 3000.0, Some(true));
                    }
                    Err(e) => {
                        c::island_toast(s, "sparkles", "error", c::t("systemOptimizer.batchError"), Some(e), 3000.0, Some(true));
                    }
                }
                changed = true;
            }
            "ext_scan" => {
                s.pages.system_optimizer.ext_scanning = false;
                if let Ok(v) = res {
                    let parsed = cfgm::parse_scan_results(&v);
                    let (new_saved, _count, next_unavailable) = cfgm::build_scan_states(&parsed);
                    {
                        let st = &mut s.pages.system_optimizer;
                        st.saved_states = new_saved.clone();
                        st.unavailable_items = next_unavailable;
                    }
                    persist_states(&new_saved);
                }
                changed = true;
            }
            _ => {}
        }
    }

    if REG_TWEAKS_SYNC_PENDING.load(Ordering::Relaxed) {
        let busy = {
            let st = &s.pages.system_optimizer;
            st.is_loading || st.is_scanning || st.ext_scanning || st.is_batch_optimizing || !st.toggling_items.is_empty()
        };
        if busy {
            tx.wake_after(Duration::from_millis(200));
        } else {
            REG_TWEAKS_SYNC_PENDING.store(false, Ordering::Relaxed);
            s.pages.system_optimizer.ext_scanning = true;
            let (names, vendors) = cfgm::collect_scan_targets();
            c::spawn_gen(TAG_SCOPE, gen, "ext_scan", async move {
                crate::api::call("scan_registry_tweaks", json!({ "names": names, "vendors": vendors })).await
            });
            changed = true;
        }
    }

    if s.pages.system_optimizer.show_notice && s.pages.system_optimizer.notice_countdown > 0 {
        if now >= s.pages.system_optimizer.notice_next_tick {
            s.pages.system_optimizer.notice_countdown = (s.pages.system_optimizer.notice_countdown - 1).max(0);
            s.pages.system_optimizer.notice_next_tick = now + 1.0;
            changed = true;
        }
        tx.wake_after(Duration::from_millis(200));
    }

    changed
}
