//! 1:1 Rune port of `src/pages/AntiCheatOptimizePage.tsx` (used as `AceOptimizePage` in App.tsx).
//! Route `/optimize/ace-optimize`.

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use rune::{col, el, row, text, El, Tx};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::icons;
use crate::pages::system_optimizer::common as c;
use crate::state::AppState;
use crate::theme::{hex, ts, R_3XL};
use crate::widgets;
use crate::ui::{self, ThemeSwitchSize};

const TAG_SCOPE: &str = "anti_cheat";

static AC_SYNC_ONCE: std::sync::Once = std::sync::Once::new();

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct AcGroup {
    #[serde(default)]
    pub key: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub vendor: String,
    #[serde(default)]
    pub games: String,
    #[serde(default)]
    pub processes: Vec<String>,
}

#[derive(Clone, Debug, Default)]
pub struct OptState {
    pub running: bool,
    pub message: String,
    pub found_count: i64,
    pub modified_count: i64,
}

#[derive(Clone, Debug, Default)]
pub struct GroupStates {
    pub priority: OptState,
    pub affinity: OptState,
    pub efficiency: OptState,
    pub registry: OptState,
}

impl GroupStates {
    pub fn field(&self, idx: usize) -> &OptState {
        match idx {
            0 => &self.priority,
            1 => &self.affinity,
            2 => &self.efficiency,
            _ => &self.registry,
        }
    }

    pub fn field_mut(&mut self, idx: usize) -> &mut OptState {
        match idx {
            0 => &mut self.priority,
            1 => &mut self.affinity,
            2 => &mut self.efficiency,
            _ => &mut self.registry,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct AcAutoDetect {
    pub enabled: bool,
    pub is_running: bool,
    pub last_check: Option<String>,
    pub total_optimized: u32,
    pub currently_optimized: Vec<String>,
}

impl AcAutoDetect {
    fn from_json(v: &Value) -> Self {
        Self {
            enabled: v.get("enabled").and_then(|x| x.as_bool()).unwrap_or(false),
            is_running: v.get("is_running").and_then(|x| x.as_bool()).unwrap_or(false),
            last_check: v.get("last_check").and_then(|x| x.as_str()).map(|s| s.to_string()),
            total_optimized: v.get("total_optimized").and_then(|x| x.as_u64()).unwrap_or(0) as u32,
            currently_optimized: v
                .get("currently_optimized")
                .and_then(|x| x.as_array())
                .map(|arr| arr.iter().filter_map(|s| s.as_str().map(|x| x.to_string())).collect())
                .unwrap_or_default(),
        }
    }
}

pub struct State {
    pub mounted: bool,
    pub gen: u64,
    pub groups: Vec<AcGroup>,
    pub states: HashMap<String, GroupStates>,
    pub auto_detect: HashMap<String, AcAutoDetect>,
    pub auto_detect_loading: HashSet<String>,
    pub auto_status_inflight: bool,
    pub next_auto_poll_at: f64,
    pub next_ui_tick_at: f64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            mounted: false,
            gen: 0,
            groups: Vec::new(),
            states: HashMap::new(),
            auto_detect: HashMap::new(),
            auto_detect_loading: HashSet::new(),
            auto_status_inflight: false,
            next_auto_poll_at: 0.0,
            next_ui_tick_at: 0.0,
        }
    }
}

fn toggle_auto_detect(s: &mut AppState, group_key: &str, enabled: bool) {
    if s.pages.anti_cheat_optimize.auto_detect_loading.contains(group_key) {
        return;
    }
    let prev_enabled = s
        .pages
        .anti_cheat_optimize
        .auto_detect
        .get(group_key)
        .map(|a| a.enabled)
        .unwrap_or(false);

    {
        let st = &mut s.pages.anti_cheat_optimize;
        st.auto_detect_loading.insert(group_key.to_string());
        let entry = st.auto_detect.entry(group_key.to_string()).or_default();
        entry.enabled = enabled;
    }

    let gen = s.pages.anti_cheat_optimize.gen;
    let gk = group_key.to_string();
    c::spawn_gen(TAG_SCOPE, gen, "toggle_auto", async move {
        let r = crate::api::call("anticheat_set_auto_detect", json!({ "groupKey": gk, "enabled": enabled })).await;
        Ok(json!({ "key": gk, "prev": prev_enabled, "r": c::pack_res(r) }))
    });
}

fn run_action(s: &mut AppState, group_key: &str, action_kind: u8) {
    // action_kind: 0 priority, 1 affinity, 2 efficiency, 3 registry apply, 4 registry restore.
    let field_idx: usize = if action_kind == 4 { 3 } else { action_kind as usize };
    {
        let st = &mut s.pages.anti_cheat_optimize;
        let gs = st.states.entry(group_key.to_string()).or_default();
        gs.field_mut(field_idx).running = true;
    }
    let gen = s.pages.anti_cheat_optimize.gen;
    let gk = group_key.to_string();
    c::spawn_gen(TAG_SCOPE, gen, "act", async move {
        let r = match action_kind {
            0 => crate::api::call("anticheat_limit_priority", json!({ "groupKey": gk })).await,
            1 => crate::api::call("anticheat_restrict_affinity", json!({ "groupKey": gk })).await,
            2 => crate::api::call("anticheat_set_efficiency", json!({ "groupKey": gk })).await,
            3 => crate::api::call("anticheat_apply_registry", json!({ "groupKey": gk })).await,
            _ => crate::api::call("anticheat_restore_registry", json!({ "groupKey": gk })).await,
        };
        Ok(json!({ "key": gk, "field": field_idx, "r": c::pack_res(r) }))
    });
}

fn format_relative_time(iso: &str) -> String {
    if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(iso) {
        let local_dt = dt.with_timezone(&chrono::Local);
        let diff_secs = chrono::Local::now().signed_duration_since(local_dt).num_seconds();
        if diff_secs < 60 {
            return format!("{diff_secs}秒前");
        }
        let diff_mins = diff_secs.div_euclid(60);
        if diff_mins < 60 {
            return format!("{diff_mins}分钟前");
        }
        let diff_hours = diff_mins.div_euclid(60);
        if diff_hours < 24 {
            return format!("{diff_hours}小时前");
        }
        return format!("{}天前", diff_hours.div_euclid(24));
    }
    iso.to_string()
}

fn mount_page(s: &mut AppState) {
    let next_gen = s.pages.anti_cheat_optimize.gen.wrapping_add(1).max(1);
    s.pages.anti_cheat_optimize = State { mounted: true, gen: next_gen, ..Default::default() };
    c::spawn_gen(TAG_SCOPE, next_gen, "groups", async {
        crate::api::call("anticheat_get_groups", json!({})).await
    });
}

fn action_item(
    g: &AcGroup,
    icon_el: El,
    title: String,
    description: Option<String>,
    badge_text: Option<String>,
    st: &OptState,
    has_restore: bool,
    apply_kind: u8,
    s: &AppState,
) -> El {
    let pal = s.pal();
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) }; // gray.700 / white
    let row_bg = if pal.dark { hex(0x171717) } else { hex(0xF7FAFC) }; // #171717 / gray.50
    let border_color = pal.solid_card_border();
    let applied = st.modified_count > 0;
    let gkey = g.key.clone();

    let mut left_titles = row().gap(4.0).min_w(0.0).items_center().child(
        text(title).font(ts(14.0, 700.0)).color(text_color).truncate(),
    );
    if let Some(desc) = description {
        left_titles = left_titles.child(
            el().help(desc).child(rune::icon(&icons::Info, 13.0).color(hex(0xA0AEC0))),
        );
    }
    if let Some(b) = badge_text {
        left_titles = left_titles.child(c::badge_subtle(&b, "purple", pal.dark, 10.0, 6.0, 0.0, 999.0, true));
    }

    let left = row()
        .gap(8.0)
        .min_w(0.0)
        .grow(1.0)
        .items_center()
        .child(icon_el)
        .child(left_titles);

    let mut right = row().gap(4.0).items_center();
    if has_restore {
        let mut rbtn = c::BtnSpec::from_scheme(c::t("optimization.aceOptimize.restore"), &pal, s.glass_on, "red", "ghost")
            .size_xs()
            .px(8.0)
            .corner_round(true)
            .radius(12.0)
            .loading(st.running)
            .loading_text("");
        solidify_btn_spec(&mut rbtn, s);
        let gkey_clone = gkey.clone();
        right = right.child(rbtn.build(s, move |s: &mut AppState, _tx: &mut Tx| {
            run_action(s, &gkey_clone, 4);
        }));
    }

    let apply_btn = {
        let mut b = if applied {
            c::BtnSpec::new(c::t("optimization.aceOptimize.applied"), &pal)
                .bg(pal.accent)
                .fg(hex(0xFFFFFF))
                .hover_bg(pal.accent)
        } else {
            // variant="outline" default gray scheme with accent text/borderColor props
            let bg = if s.glass_on { pal.glass_btn_bg } else { if pal.dark { crate::theme::rgba(255, 255, 255, 0.12) } else { crate::theme::hex(0xEDF2F7) } };
            c::BtnSpec::new(c::t("optimization.aceOptimize.apply"), &pal)
                .bg(bg)
                .fg(pal.accent)
                .hover_bg(if s.glass_on { pal.glass_btn_hover } else { hex(c::pal_hex("gray", 100)) })
                .border_color(pal.accent)
        };
        b = b.size_xs().px(12.0).radius(12.0).loading(st.running).loading_text("");
        solidify_btn_spec(&mut b, s);
        b.build(s, move |s: &mut AppState, _tx: &mut Tx| run_action(s, &gkey, apply_kind))
    };
    right = right.child(apply_btn);

    row()
        .w_full()
        .justify_between()
        .items_center()
        .gap(8.0)
        .padding(8.0)
        .radius(16.0) // borderRadius="lg"
        .continuous_corners()
        .fill(row_bg)
        .border(1.0, border_color)
        .child(left)
        .child(right)
}

fn solidify_btn_spec(b: &mut c::BtnSpec, s: &AppState) {
    if !s.glass_on {
        let pal = s.pal();
        b.bg = pal.solidify_btn_bg(b.bg);
        b.hover_bg = pal.solidify_btn_hover(b.bg, b.hover_bg);
    }
}

fn group_card(g: &AcGroup, s: &AppState) -> El {
    let pal = s.pal();
    let st = &s.pages.anti_cheat_optimize;
    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) };
    let sub_text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) }; // gray.500 / #ffffff
    let border_color = pal.solid_card_border();
    let icon_bg = if pal.dark { hex(0x222222) } else { hex(0xFFFFFF) };

    let empty_gs = GroupStates::default();
    let gs = st.states.get(&g.key).unwrap_or(&empty_gs);
    let ad = st.auto_detect.get(&g.key);
    let ad_enabled = ad.map(|a| a.enabled).unwrap_or(false);
    let ad_loading = st.auto_detect_loading.contains(&g.key);

    // Header
    let mut name_row = row().gap(4.0).items_center().min_w(0.0).child(
        text(g.name.clone()).font(ts(16.0, 700.0)).color(heading_color).truncate(),
    );
    if !g.vendor.is_empty() {
        name_row = name_row.child(text(format!("· {}", g.vendor)).font(ts(12.0, 400.0)).color(hex(0x718096)));
    }

    let icon_box = row()
        .size(40.0, 40.0)
        .radius(16.0)
        .continuous_corners()
        .fill(icon_bg)
        .border(1.0, border_color)
        .center()
        .child(rune::icon(&icons::Shield, 18.0).color(if g.key == "ace" { hex(0xDD6B20) } else { pal.accent }));

    let title_block = col()
        .min_w(0.0)
        .grow(1.0)
        .gap(0.0)
        .child(name_row)
        .child(text(g.games.clone()).font(ts(12.0, 400.0)).color(sub_text_color).truncate());

    let gkey_sw = g.key.clone();
    let mut sw = ui::theme_switch_sized(
        &format!("ac-auto-switch-{}", g.key),
        ThemeSwitchSize::Sm,
        ad_enabled,
        s,
        move |s: &mut AppState, checked: bool, _tx: &mut Tx| {
            toggle_auto_detect(s, &gkey_sw, checked);
        },
    );
    if ad_loading {
        sw = sw.inert().opacity(0.5).disabled(true);
    }

    let auto_ctrl = row()
        .gap(8.0)
        .items_center()
        .help("自动检测并优化".to_string())
        .child(text("自动优化".to_string()).font(ts(12.0, 400.0)).color(sub_text_color))
        .child(sw);

    let header_row = row()
        .w_full()
        .justify_between()
        .items_center()
        .gap(8.0)
        .child(
            row()
                .gap(12.0)
                .min_w(0.0)
                .grow(1.0)
                .items_center()
                .child(icon_box)
                .child(title_block),
        )
        .child(auto_ctrl);

    let icon_c = pal.accent;
    let actions_col = col()
        .w_full()
        .gap(8.0)
        .child(action_item(
            g,
            rune::icon(&icons::Gauge, 16.0).color(icon_c),
            c::t("optimization.aceOptimize.aceLimit.title"),
            Some(format!("将 {} 进程优先级降为「低」，减少 CPU 抢占，释放更多资源给游戏", g.name)),
            None,
            gs.field(0),
            false,
            0,
            s,
        ))
        .child(action_item(
            g,
            rune::icon(&icons::Cpu, 16.0).color(icon_c),
            c::t("optimization.aceOptimize.aceLimit.affinityTitle"),
            Some(format!("限制 {} 进程仅使用 E 核（小核）运行，避免占用游戏关键的大核 CPU 资源", g.name)),
            None,
            gs.field(1),
            false,
            1,
            s,
        ))
        .child(action_item(
            g,
            rune::icon(&icons::Zap, 16.0).color(icon_c),
            c::t("optimization.aceOptimize.aceEfficiency.title"),
            Some(format!("对 {} 进程启用后台节能调度：低于正常优先级 + 后台 I/O 节流 + 低内存优先级，大幅减少后台资源占用", g.name)),
            None,
            gs.field(2),
            false,
            2,
            s,
        ))
        .child(action_item(
            g,
            rune::icon(&icons::Settings2, 16.0).color(icon_c),
            c::t("optimization.aceOptimize.aceRegistry.title"),
            Some(format!("通过 IFEO 注册表在进程启动时强制限制 {} 的 CPU/IO 优先级，进程无法自行改回；需重启相关进程后生效，有一定风险", g.name)),
            Some(c::t("optimization.aceOptimize.aceRegistry.badge")),
            gs.field(3),
            true,
            3,
            s,
        ));

    let mut root = col().w_full().gap(12.0).child(header_row).child(actions_col);

    if let Some(ad) = ad {
        if !ad.currently_optimized.is_empty() || ad.last_check.is_some() {
            let mut info_row = row().gap(8.0).flex_wrap().items_center();
            if !ad.currently_optimized.is_empty() {
                let label = c::tf(
                    "optimization.aceOptimize.autoDetect.optimizing",
                    &[("count", &ad.currently_optimized.len().to_string())],
                );
                info_row = info_row.child(c::badge_subtle(&label, "green", pal.dark, 10.0, 4.0, 0.0, 4.0, false));
            }
            let last_str = ad
                .last_check
                .as_deref()
                .map(format_relative_time)
                .unwrap_or_else(|| c::t("optimization.aceOptimize.autoDetect.never"));
            info_row = info_row.child(
                text(format!("{}: {}", c::t("optimization.aceOptimize.autoDetect.lastCheck"), last_str))
                    .font(ts(10.0, 400.0))
                    .color(sub_text_color)
                    .wrap(),
            );
            root = root.child(info_row);
        }
    }

    let inner = col().w_full().padding(20.0).child(root);
    widgets::liquid_glass_card(inner, s, widgets::GlassCardOpts { radius: R_3XL, ..Default::default() })
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let st = &s.pages.anti_cheat_optimize;
    let vw = cx.window_width();

    let cols = if vw >= 1536.0 {
        4
    } else if vw >= 1280.0 {
        3
    } else if vw >= 768.0 {
        2
    } else {
        1
    };

    let cards: Vec<El> = st.groups.iter().map(|g| group_card(g, s)).collect();

    let mut inner = col().w_full().max_w(1500.0).px(if vw >= 768.0 { 16.0 } else { 8.0 });
    if st.groups.is_empty() {
        let sub_text_color = if s.dark { hex(0xFFFFFF) } else { hex(0x718096) };
        inner = inner.child(text("加载中...".to_string()).font(ts(14.0, 400.0)).color(sub_text_color));
    } else {
        inner = inner.child(c::simple_grid(cards, cols, 20.0));
    }

    col()
        .w_full()
        .min_w(0.0)
        .pt(32.0)
        .pb(32.0)
        .key("anti-cheat-page-root")
        .on_mount(|s: &mut AppState, _tx: &mut Tx| mount_page(s))
        .on_unmount(|s: &mut AppState, _tx: &mut Tx| {
            s.pages.anti_cheat_optimize.mounted = false;
        })
        .child(widgets::page_header(&c::t("optimization.aceOptimize.title"), None, true, s))
        .child(row().w_full().justify_center().child(inner))
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    AC_SYNC_ONCE.call_once(|| {
        s.listen("anticheat-action-result", |s: &mut AppState, p: &Value| {
            let key = p.get("key").and_then(|x| x.as_str()).unwrap_or("");
            if key.is_empty() {
                return;
            }
            let field = p.get("field").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
            let Some(result) = p.get("result") else {
                return;
            };
            let msg = result.get("message").and_then(|x| x.as_str()).unwrap_or("").to_string();
            let found = result.get("found_count").and_then(|x| x.as_i64()).unwrap_or(0);
            let count = result.get("count").and_then(|x| x.as_i64()).unwrap_or(0);
            let gs = s.pages.anti_cheat_optimize.states.entry(key.to_string()).or_default();
            let opt = gs.field_mut(field.min(3));
            opt.modified_count = count;
            opt.found_count = found;
            opt.message = msg;
        });
    });

    if !s.pages.anti_cheat_optimize.mounted {
        return false;
    }
    let mut changed = false;
    let gen = s.pages.anti_cheat_optimize.gen;

    for (sub, res) in c::drain_gen(TAG_SCOPE, gen) {
        match sub.as_str() {
            "groups" => {
                match res {
                    Ok(v) => {
                        let groups: Vec<AcGroup> = serde_json::from_value(v).unwrap_or_default();
                        let mut states = HashMap::new();
                        for g in &groups {
                            states.insert(g.key.clone(), GroupStates::default());
                        }
                        let st = &mut s.pages.anti_cheat_optimize;
                        st.groups = groups;
                        st.states = states;
                        st.next_auto_poll_at = 0.0;
                    }
                    Err(_) => {
                        // React logs to console only on anticheat_get_groups failure.
                    }
                }
                changed = true;
            }
            "status_all" => {
                s.pages.anti_cheat_optimize.auto_status_inflight = false;
                if let Ok(v) = res {
                    if let Some(map) = v.as_object() {
                        let st = &mut s.pages.anti_cheat_optimize;
                        for (k, val) in map {
                            let next = AcAutoDetect::from_json(val);
                            if st.auto_detect.get(k) != Some(&next) {
                                st.auto_detect.insert(k.clone(), next);
                                changed = true;
                            }
                        }
                    }
                }
            }
            "act" => {
                if let Ok(env) = res {
                    let key = env.get("key").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let field = env.get("field").and_then(|x| x.as_u64()).unwrap_or(0) as usize;
                    let mut toast_title = String::new();
                    let mut toast_status = "info".to_string();
                    if let Some(r) = env.get("r") {
                        match c::unpack_owned(r) {
                            Ok(rv) => {
                                let success = rv.get("success").and_then(|x| x.as_bool()).unwrap_or(false);
                                let msg = rv.get("message").and_then(|x| x.as_str()).unwrap_or("").to_string();
                                let found = rv.get("found_count").and_then(|x| x.as_i64()).unwrap_or(0);
                                let count = rv.get("count").and_then(|x| x.as_i64()).unwrap_or(0);
                                {
                                    let gs = s.pages.anti_cheat_optimize.states.entry(key).or_default();
                                    let opt = gs.field_mut(field.min(3));
                                    opt.running = false;
                                    opt.message = msg.clone();
                                    opt.found_count = found;
                                    opt.modified_count = count;
                                }
                                toast_title = msg;
                                toast_status = if success { "success".to_string() } else { "info".to_string() };
                            }
                            Err(e) => {
                                {
                                    let gs = s.pages.anti_cheat_optimize.states.entry(key).or_default();
                                    let opt = gs.field_mut(field.min(3));
                                    opt.running = false;
                                    opt.message = e.clone();
                                    opt.found_count = 0;
                                    opt.modified_count = 0;
                                }
                                toast_title = e;
                                toast_status = "error".to_string();
                            }
                        }
                    }
                    c::island_toast(s, "shield", &toast_status, toast_title, None, 2200.0, None);
                    changed = true;
                }
            }
            "toggle_auto" => {
                if let Ok(env) = res {
                    let key = env.get("key").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let prev = env.get("prev").and_then(|x| x.as_bool()).unwrap_or(false);
                    let cur_enabled = s.pages.anti_cheat_optimize.auto_detect.get(&key).map(|a| a.enabled).unwrap_or(!prev);
                    s.pages.anti_cheat_optimize.auto_detect_loading.remove(&key);
                    if let Some(r) = env.get("r") {
                        match c::unpack_owned(r) {
                            Ok(_) => {
                                s.pages.anti_cheat_optimize.next_auto_poll_at = 0.0;
                                c::island_toast(
                                    s,
                                    "shield",
                                    "success",
                                    if cur_enabled { "已启用自动检测" } else { "已禁用自动检测" },
                                    None,
                                    2200.0,
                                    None,
                                );
                            }
                            Err(e) => {
                                let entry = s.pages.anti_cheat_optimize.auto_detect.entry(key).or_default();
                                entry.enabled = prev;
                                s.pages.anti_cheat_optimize.next_auto_poll_at = 0.0;
                                c::island_toast(s, "shield", "error", e, None, 2200.0, None);
                            }
                        }
                    }
                    changed = true;
                }
            }
            _ => {}
        }
    }

    // 3s interval polling of auto-detect statuses for all groups (matches React setInterval(3000)).
    let (need_poll, groups_keys) = {
        let st = &s.pages.anti_cheat_optimize;
        let need = !st.groups.is_empty() && !st.auto_status_inflight && now >= st.next_auto_poll_at;
        let keys: Vec<String> = st.groups.iter().map(|g| g.key.clone()).collect();
        (need, keys)
    };

    if !groups_keys.is_empty() {
        if need_poll {
            s.pages.anti_cheat_optimize.auto_status_inflight = true;
            s.pages.anti_cheat_optimize.next_auto_poll_at = now + 3.0;
            c::spawn_gen(TAG_SCOPE, gen, "status_all", async move {
                let mut map = serde_json::Map::new();
                for k in groups_keys {
                    if let Ok(v) = crate::api::call("anticheat_get_auto_detect_status", json!({ "groupKey": k.clone() })).await {
                        map.insert(k, v);
                    }
                }
                Ok(Value::Object(map))
            });
        }
        if now >= s.pages.anti_cheat_optimize.next_ui_tick_at {
            s.pages.anti_cheat_optimize.next_ui_tick_at = now + 1.0;
            changed = true;
        }
        let next_poll = s.pages.anti_cheat_optimize.next_auto_poll_at;
        let next_tick = s.pages.anti_cheat_optimize.next_ui_tick_at;
        let poll_ms = (((next_poll - now).max(0.05)) * 1000.0) as u64;
        let tick_ms = (((next_tick - now).max(0.05)) * 1000.0) as u64;
        let wake_ms = poll_ms.min(tick_ms).clamp(50, 1000);
        tx.wake_after(Duration::from_millis(wake_ms));
    }

    changed
}
