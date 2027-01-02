//! 1:1 port of `src/components/ui/sidebar.tsx` with NexBox Rule 54 lens interaction.
//! Floating pill bar (left vertical or top horizontal), 8px padding/gap, 48x48 items,
//! neutral selected background + accent icon/text, 40% lens growth that never scales icons/text,
//! lens-covered items tint to accent and restore when the lens leaves, 0.22s release fade-in
//! and ~0.25s spring shrink back; non-glass uses opaque `#333333`/`#e8e8e8` without refraction.

use std::collections::HashMap;
use std::time::Duration;

use rune::{col, el, icon, row, text, BackdropBlur, Color, Curve, Cx, Easing, El, Phase, Shadow, SubtreeCaptureOptions, SurfaceFit, Tx};

use crate::glass::{lens_slot, MARK_NAV_LENS};
use crate::icons;
use crate::shell::ui_state::{with_ui, with_ui_mut, NavLayoutAnim, ShellUiState};
use crate::state::AppState;
use crate::theme::{hex, rgba, ts_lh, Pal};

pub const HIDEABLE_NAV_PATHS: &[&str] = &[
    "/hardware", "/tools", "/builtin-tools", "/optimization", "/system-optimizer",
    "/music", "/delta-force", "/steam", "/minecraft", "/custom",
];

const NAV_LENS_SIZE: f32 = 48.0;
const NAV_STEP: f32 = 56.0; // 48 item + 8 gap (Rule 54)
const NAV_DRAG_MOVE_ACTIVATE_PX: f32 = 6.0;
const NAV_LENS_PRESS_GROWTH: f32 = 0.4;
const NAV_SWAP_SECS: f64 = 0.18;

pub fn nav_storage_key(path: &str) -> String {
    format!("nexbox_nav_visible_{}", path.replace('/', "").replace('-', "_"))
}

/// Active item fill used as the resting glass-lens tint (dark rgba(0,0,0,0.45), light rgba(255,255,255,0.7)).
pub(crate) fn nav_lens_rest_fill(dark: bool) -> [f32; 4] {
    with_ui(|u| {
        let alpha = if u.active_fill_visible { u.active_fill_alpha } else { 0.0 };
        if !(alpha > 0.0) {
            return [0.0, 0.0, 0.0, 0.0];
        }
        if dark { [0.0, 0.0, 0.0, 0.45 * alpha] } else { [1.0, 1.0, 1.0, 0.70 * alpha] }
    })
}

#[derive(Clone, Copy)]
struct NavDef {
    path: &'static str,
    icon_name: &'static str,
    custom_kind: u8, // 0 lucide, 1 deltaforce, 2 steam, 3 epic, 4 minecraft
    custom_size: f32,
    label_key: &'static str,
}

const ALL_NAV_DEFS: &[NavDef] = &[
    NavDef { path: "/", icon_name: "Home", custom_kind: 0, custom_size: 20.0, label_key: "sidebar.home" },
    NavDef { path: "/hardware", icon_name: "Cpu", custom_kind: 0, custom_size: 20.0, label_key: "sidebar.hardware" },
    NavDef { path: "/tools", icon_name: "Wrench", custom_kind: 0, custom_size: 20.0, label_key: "sidebar.tools" },
    NavDef { path: "/builtin-tools", icon_name: "Package", custom_kind: 0, custom_size: 20.0, label_key: "sidebar.builtinTools" },
    NavDef { path: "/optimization", icon_name: "TrendingUp", custom_kind: 0, custom_size: 20.0, label_key: "sidebar.optimization" },
    NavDef { path: "/system-optimizer", icon_name: "Settings2", custom_kind: 0, custom_size: 20.0, label_key: "sidebar.systemOptimizer" },
    NavDef { path: "/music", icon_name: "Music", custom_kind: 0, custom_size: 20.0, label_key: "sidebar.music" },
    NavDef { path: "/delta-force", icon_name: "Crosshair", custom_kind: 1, custom_size: 20.0, label_key: "sidebar.deltaForce" },
    NavDef { path: "/steam", icon_name: "Gamepad2", custom_kind: 2, custom_size: 20.0, label_key: "sidebar.steam" },
    NavDef { path: "/minecraft", icon_name: "Gamepad2", custom_kind: 4, custom_size: 20.0, label_key: "sidebar.minecraft" },
    NavDef { path: "/custom", icon_name: "LayoutGrid", custom_kind: 0, custom_size: 20.0, label_key: "sidebar.custom" },
    NavDef { path: "/settings", icon_name: "Settings", custom_kind: 0, custom_size: 20.0, label_key: "sidebar.settings" },
];

fn find_def(path: &str) -> Option<NavDef> {
    ALL_NAV_DEFS.iter().copied().find(|d| d.path == path)
}

fn visible_items(store_build: bool, vis: &HashMap<String, bool>, order: &Option<Vec<String>>) -> Vec<NavDef> {
    // 1) navItems after IS_STORE_BUILD filter.
    let base: Vec<NavDef> = ALL_NAV_DEFS
        .iter()
        .copied()
        .filter(|d| !(store_build && d.path == "/tools"))
        .collect();

    // 2) sortedNavItems: home first, settings last, middle ordered by navOrder.
    let mut sorted: Vec<NavDef> = Vec::with_capacity(base.len());
    let push_unique = |list: &mut Vec<NavDef>, d: NavDef| {
        if !list.iter().any(|x| x.path == d.path) {
            list.push(d);
        }
    };

    if let Some(home) = find_def("/") {
        sorted.push(home);
    }
    if let Some(ord) = order {
        for p in ord {
            if p == "/" || p == "/settings" {
                continue;
            }
            if let Some(d) = base.iter().copied().find(|d| d.path == p.as_str()) {
                push_unique(&mut sorted, d);
            }
        }
    }
    for d in base.iter().copied() {
        if d.path == "/" || d.path == "/settings" {
            continue;
        }
        push_unique(&mut sorted, d);
    }
    if let Some(settings) = find_def("/settings") {
        push_unique(&mut sorted, settings);
    }

    // 3) Filter visibility ("/" and "/settings" always visible; "/custom" defaults hidden).
    sorted
        .into_iter()
        .filter(|d| {
            if d.path == "/" || d.path == "/settings" {
                return true;
            }
            let def = if d.path == "/custom" { false } else { true };
            vis.get(d.path).copied().unwrap_or(def)
        })
        .collect()
}

fn route_pathname(route: &str) -> &str {
    route.split('?').next().unwrap_or(route)
}

/// Sidebar's selected item path for `route`: exact visible item match first, otherwise walk
/// `widgets::resolve_parent` up the parent chain until a visible sidebar item matches (e.g.
/// `/display-filter` -> `/builtin-tools`, `/optimize/*` -> `/optimization`). `None` when no item owns it.
fn selected_nav_path_for(items: &[NavDef], route: &str) -> Option<&'static str> {
    let pathname = route_pathname(route);
    if let Some(d) = items.iter().find(|d| d.path == pathname) {
        return Some(d.path);
    }
    let mut cur = pathname;
    for _ in 0..8 {
        let Some(parent) = crate::widgets::resolve_parent(cur) else {
            return None;
        };
        if let Some(d) = items.iter().find(|d| d.path == parent) {
            return Some(d.path);
        }
        cur = parent;
    }
    None
}

fn item_pos(idx: usize, is_top: bool) -> (f32, f32) {
    if is_top {
        (idx as f32 * NAV_STEP, 0.0)
    } else {
        (0.0, idx as f32 * NAV_STEP)
    }
}

fn item_pos2(idx: usize, is_top: bool) -> [f32; 2] {
    let (x, y) = item_pos(idx, is_top);
    [x, y]
}

fn stage_size(n: usize, is_top: bool) -> (f32, f32) {
    let n = n.max(1) as f32;
    let along = n * NAV_LENS_SIZE + (n - 1.0) * 8.0;
    if is_top {
        (along, NAV_LENS_SIZE)
    } else {
        (NAV_LENS_SIZE, along)
    }
}

const NAV_LAYOUT_SETTLE_SECS: f64 = 0.7;

fn nav_layout_p(elapsed: f64) -> f32 {
    if elapsed <= 0.0 {
        return 0.0;
    }
    if elapsed >= NAV_LAYOUT_SETTLE_SECS {
        return 1.0;
    }
    let t = elapsed as f32;
    let w = std::f32::consts::TAU / 0.4;
    1.0 - (1.0 + w * t) * (-w * t).exp()
}

fn lerp_pos(a: [f32; 2], b: [f32; 2], p: f32) -> [f32; 2] {
    [a[0] + (b[0] - a[0]) * p, a[1] + (b[1] - a[1]) * p]
}

fn clamp_pos_in_stage(pos: [f32; 2], stage: [f32; 2]) -> [f32; 2] {
    [
        pos[0].clamp(0.0, (stage[0] - NAV_LENS_SIZE).max(0.0)),
        pos[1].clamp(0.0, (stage[1] - NAV_LENS_SIZE).max(0.0)),
    ]
}

fn displayed_nav_layout(u: &ShellUiState, is_top: bool, now: f64) -> (HashMap<String, [f32; 2]>, [f32; 2]) {
    let (tw, th) = stage_size(u.nav_layout_paths.len(), is_top);
    let target_stage = [tw, th];
    let mut out = HashMap::with_capacity(u.nav_layout_paths.len());
    if let Some(anim) = &u.nav_layout_anim {
        let p = nav_layout_p(now - anim.t0);
        let stage = lerp_pos(anim.from_stage, target_stage, p);
        for (i, path) in u.nav_layout_paths.iter().enumerate() {
            let to = item_pos2(i, is_top);
            let from = anim.from_pos.get(path).copied().unwrap_or_else(|| clamp_pos_in_stage(to, anim.from_stage));
            out.insert(path.clone(), lerp_pos(from, to, p));
        }
        (out, stage)
    } else {
        for (i, path) in u.nav_layout_paths.iter().enumerate() {
            out.insert(path.clone(), item_pos2(i, is_top));
        }
        (out, target_stage)
    }
}

fn displayed_stage_size(u: &ShellUiState, count: usize, is_top: bool, now: f64) -> (f32, f32) {
    let (tw, th) = stage_size(count, is_top);
    if let Some(anim) = &u.nav_layout_anim {
        let p = nav_layout_p(now - anim.t0);
        let stage = lerp_pos(anim.from_stage, [tw, th], p);
        (stage[0], stage[1])
    } else {
        (tw, th)
    }
}

fn lens_draw_rect(u: &ShellUiState) -> (f32, f32, f32, f32, f32) {
    // 实时背景（视频/纯色）下透镜走非玻璃块且依赖 live_offset 定位，不能有按压放大（否则
    // left/top 相对未随视图重建的块尺寸偏移，滑块和图标错位）。
    let lift = if matches!(u.bg_mode.as_str(), "image" | "preset") {
        u.lens_lift.clamp(0.0, 1.15)
    } else {
        0.0
    };
    let scale = 1.0 + NAV_LENS_PRESS_GROWTH * lift;
    let w = NAV_LENS_SIZE * scale;
    let h = NAV_LENS_SIZE * scale;
    let left = u.lens_px - (w - NAV_LENS_SIZE) * 0.5;
    let top = u.lens_py - (h - NAV_LENS_SIZE) * 0.5;
    (left, top, w, h, 24.0 * scale)
}

// Fixed-footprint RetainedRegion hosts so `lift_q` changes (lens w/h/r and shadow geometry) rebuild
// only these two tiny subtrees via isolated splice instead of committing the whole root view.
// Outer host layout box never changes size; position rides `nav_lens_stage_off` (Live offset).
const NAV_LENS_HOST_BOX: f32 = 96.0;

fn nav_lens_shadow_region() -> &'static rune::RetainedRegion {
    static R: std::sync::OnceLock<rune::RetainedRegion> = std::sync::OnceLock::new();
    R.get_or_init(rune::RetainedRegion::new)
}

fn nav_lens_slot_region() -> &'static rune::RetainedRegion {
    static R: std::sync::OnceLock<rune::RetainedRegion> = std::sync::OnceLock::new();
    R.get_or_init(rune::RetainedRegion::new)
}

thread_local! {
    static LAST_LENS_LIFT_Q: std::cell::Cell<i32> = const { std::cell::Cell::new(i32::MIN) };
    // A2 memo: bumps whenever a bypassed live view runs so the next memo call misses once and caches
    // the freshly settled subtree. Holds only an integer counter, never clock/lens floats.
    static SIDEBAR_MEMO_EPOCH: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
    // A2 capture: serializes nav-visuals capture requests while one callback is still pending.
    static NAV_CAPTURE_IN_FLIGHT: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static NAV_CAPTURE_SINCE: std::cell::Cell<f64> = const { std::cell::Cell::new(0.0) };
    static LAST_LENS_NEED_BACKDROP: std::cell::Cell<Option<bool>> = const { std::cell::Cell::new(None) };
}

fn lens_lift_q(lift: f32) -> i32 {
    (lift.clamp(0.0, 1.15) * 1024.0).round() as i32
}

fn invalidate_nav_lens_lift_regions(lift: f32) -> bool {
    let q = lens_lift_q(lift);
    if LAST_LENS_LIFT_Q.with(|c| c.get()) == q {
        return true;
    }
    let sr = nav_lens_shadow_region();
    let lr = nav_lens_slot_region();
    let shadow_ok = sr.is_mounted();
    let slot_ok = lr.is_mounted();
    if !shadow_ok && !slot_ok {
        return false;
    }
    LAST_LENS_LIFT_Q.with(|c| c.set(q));
    if shadow_ok {
        sr.token().invalidate();
    }
    if slot_ok {
        lr.token().invalidate();
    }
    true
}

fn retarget_lens_pos(u: &mut ShellUiState, items: &[NavDef], route: &str, is_top: bool) -> bool {
    let pathname = selected_nav_path_for(items, route).unwrap_or("");
    if let Some(idx) = items.iter().position(|d| d.path == pathname) {
        let (x, y) = item_pos(idx, is_top);
        u.lens_tx = x;
        u.lens_ty = y;
        u.lens_vertical = !is_top;
        true
    } else {
        u.lens_vertical = !is_top;
        false
    }
}

fn retarget_lens(u: &mut ShellUiState, items: &[NavDef], route: &str, snap: bool, is_top: bool) {
    if retarget_lens_pos(u, items, route, is_top) {
        if snap || !u.lens_init {
            u.lens_init = true;
            u.lens_tlift = 0.0;
            u.lens_releasing = false;
            u.lens_px = u.lens_tx;
            u.lens_py = u.lens_ty;
            u.lens_lift = 0.0;
            u.lens_vx = 0.0;
            u.lens_vy = 0.0;
            u.lens_vlift = 0.0;
        }
    } else {
        u.lens_vertical = !is_top;
    }
}

fn approach_linear(cur: &mut f32, target: f32, dt: f32, dur: f32) -> bool {
    if (*cur - target).abs() < 1e-4 {
        *cur = target;
        return false;
    }
    let step = (dt / dur.max(0.01)).min(1.0);
    let next = *cur + (target - *cur).signum() * step;
    let done = if target >= *cur { next >= target } else { next <= target };
    *cur = if done { target } else { next };
    true
}

/// Port of `runLensSpring` (`sidebar.tsx` lines 765-849) + Rule 54 fade envelopes.
/// Returns true when lens/background still animating (keep waking `poll`).
fn tick_lens(u: &mut ShellUiState, items: &[NavDef], route: &str, is_top: bool, now: f64, dt: f32) -> (bool, bool) {
    if !u.lens_init {
        retarget_lens(u, items, route, true, is_top);
    }

    let pathname = selected_nav_path_for(items, route).unwrap_or("");
    let layout_anim = u.nav_layout_anim.as_ref().map(|anim| {
        let elapsed = (now - anim.t0).max(0.0);
        let done = elapsed >= NAV_LAYOUT_SETTLE_SECS;
        let p = if done { 1.0 } else { nav_layout_p(elapsed) };
        (anim.from_stage, anim.from_pos.get(pathname).copied(), p, done)
    });
    let layout_disp: Option<[f32; 2]> = if let Some((from_stage, from_opt, p, done)) = layout_anim {
        if let Some(idx) = items.iter().position(|d| d.path == pathname) {
            let to = item_pos2(idx, is_top);
            let from = from_opt.unwrap_or_else(|| clamp_pos_in_stage(to, from_stage));
            let disp = if done { to } else { lerp_pos(from, to, p) };
            u.lens_tx = to[0];
            u.lens_ty = to[1];
            u.lens_px = disp[0];
            u.lens_py = disp[1];
            u.lens_vx = 0.0;
            u.lens_vy = 0.0;
            if done {
                u.nav_layout_anim = None;
            }
            Some(disp)
        } else {
            if done {
                u.nav_layout_anim = None;
            }
            None
        }
    } else {
        None
    };
    let layout_active = u.nav_layout_anim.is_some();
    let layout_moving = layout_disp.is_some();

    let dt = dt.clamp(0.001, 0.032);
    let steps = 2;
    let h = dt / steps as f32;
    let returning = u.lens_tlift == 0.0;
    let lift_stiffness = if returning { 210.0 } else { 460.0 };
    let lift_damping = if returning { 26.0 } else { 31.0 };
    let dragging = u.dragging;

    for _ in 0..steps {
        if !dragging && layout_disp.is_none() {
            u.lens_vx += ((u.lens_tx - u.lens_px) * 400.0 - u.lens_vx * 30.0) * h;
            u.lens_px += u.lens_vx * h;
            u.lens_vy += ((u.lens_ty - u.lens_py) * 400.0 - u.lens_vy * 30.0) * h;
            u.lens_py += u.lens_vy * h;
        }
        u.lens_vlift += ((u.lens_tlift - u.lens_lift) * lift_stiffness - u.lens_vlift * lift_damping) * h;
        u.lens_lift += u.lens_vlift * h;
    }

    if u.lens_releasing {
        let arrived = (u.lens_px - u.lens_tx).abs() < 0.6
            && (u.lens_py - u.lens_ty).abs() < 0.6
            && u.lens_lift > 0.94;
        let timed_out = now - u.lens_release_t0 > 0.45;
        if arrived || timed_out {
            u.lens_releasing = false;
            u.lens_tlift = 0.0;
            retarget_lens_pos(u, items, route, is_top);
        }
    }

    let resting = !u.press_active && !u.dragging && u.lens_tlift == 0.0 && !u.lens_releasing;
    let visible_threshold = 0.5_f32;
    let landed = resting
        && (u.lens_px - u.lens_tx).abs() <= visible_threshold
        && (u.lens_py - u.lens_ty).abs() <= visible_threshold
        && u.lens_lift.max(0.0) * NAV_LENS_PRESS_GROWTH * NAV_LENS_SIZE <= visible_threshold;
    let settled = (u.lens_px - u.lens_tx).abs() < 0.06
        && (u.lens_py - u.lens_ty).abs() < 0.06
        && (u.lens_lift - u.lens_tlift).abs() < 0.001
        && u.lens_vx.abs() < 0.4
        && u.lens_vy.abs() < 0.4
        && u.lens_vlift.abs() < 0.01;

    let mut spring_moving = true;
    if landed || settled {
        u.lens_px = u.lens_tx;
        u.lens_py = u.lens_ty;
        u.lens_lift = u.lens_tlift;
        u.lens_vx = 0.0;
        u.lens_vy = 0.0;
        u.lens_vlift = 0.0;
        if resting && !u.active_fill_visible {
            u.active_fill_visible = true;
        }
        spring_moving = false;
    }

    // While nav items animate to a new layout, lock the lens to the selected button's
    // interpolated slot so the capsule/stage motion cannot desync their springs.
    if let Some(d) = layout_disp {
        u.lens_px = d[0];
        u.lens_py = d[1];
        u.lens_vx = 0.0;
        u.lens_vy = 0.0;
        if layout_active {
            spring_moving = true;
        }
    }

    // Neutral selected background fades in over 0.22s on release; fades out quickly on press.
    let af_target = if u.active_fill_visible { 1.0 } else { 0.0 };
    let af_dur = if af_target > u.active_fill_alpha { 0.22 } else { 0.14 };
    let af_moving = approach_linear(&mut u.active_fill_alpha, af_target, dt, af_dur);

    // Enlarged press/drag block fades out over ~0.25s as lens shrinks back.
    let pb_target = if u.active_fill_visible { 0.0 } else { 1.0 };
    let pb_dur = if pb_target > u.press_block_alpha { 0.12 } else { 0.25 };
    let pb_moving = approach_linear(&mut u.press_block_alpha, pb_target, dt, pb_dur);

    let mut awake = spring_moving || af_moving || pb_moving
        || u.press_active || u.dragging || u.lens_releasing || layout_active;
    // 兜底看门狗：任何原因导致 `awake` 长时间保持为真（弹簧/淡入未收敛、按压/拖拽 Up 事件丢失等）
    // 都会让 `poll` 每帧 `wake_after(ZERO)` 顶着 180Hz 满速空转（poll 还是返回 false，CPU 飙高）。
    // 超过 2.5s 直接吸附到目标并清掉交互状态，保证空闲后必然停下来。
    // 例外：按压/拖拽中且鼠标键确实还按着——这是用户在正常操作（按住慢慢拖），不是事件丢失，不能打断，
    // 否则一次按住超过 2.5s 的拖拽会被拉回选中项；这段按住的时间也不计入 2.5s。
    let held = (u.press_active || u.dragging) && primary_pointer_down();
    if awake {
        if held || u.lens_awake_t0 <= 0.0 {
            u.lens_awake_t0 = now;
        } else if now - u.lens_awake_t0 > 2.5 {
            if u.press_active || u.dragging || u.lens_releasing {
                u.press_active = false;
                u.dragging = false;
                u.lens_releasing = false;
            }
            u.lens_tlift = 0.0;
            u.active_fill_visible = true;
            let _ = retarget_lens_pos(u, items, route, is_top);
            u.lens_px = u.lens_tx;
            u.lens_py = u.lens_ty;
            u.lens_lift = u.lens_tlift;
            u.lens_vx = 0.0;
            u.lens_vy = 0.0;
            u.lens_vlift = 0.0;
            u.active_fill_alpha = if u.active_fill_visible { 1.0 } else { 0.0 };
            u.press_block_alpha = if u.active_fill_visible { 0.0 } else { 1.0 };
            u.nav_layout_anim = None;
            u.lens_awake_t0 = 0.0;
            awake = false;
        }
    } else {
        u.lens_awake_t0 = 0.0;
    }
    let commit = awake || layout_moving;
    (awake, commit)
}

pub fn retarget_for_layout(s: &AppState) {
    let store_build = s.ctx.store_build();
    let route = s.route.clone();
    let now = s.now;
    with_ui_mut(|u| {
        let is_top = u.nav_position == "top";
        let items = visible_items(store_build, &u.nav_visibility, &u.nav_order);
        let new_paths: Vec<String> = items.iter().map(|d| d.path.to_string()).collect();
        if !u.press_active && !u.dragging {
            if u.nav_layout_paths != new_paths {
                u.nav_layout_epoch = u.nav_layout_epoch.wrapping_add(1);
                if u.lens_init && !u.nav_layout_paths.is_empty() {
                    let (old_pos, old_stage) = displayed_nav_layout(u, is_top, now);
                    let mut from_pos = HashMap::with_capacity(new_paths.len());
                    for (i, path) in new_paths.iter().enumerate() {
                        let to = item_pos2(i, is_top);
                        let from = old_pos.get(path).copied().unwrap_or_else(|| clamp_pos_in_stage(to, old_stage));
                        from_pos.insert(path.clone(), from);
                    }
                    u.nav_layout_anim = Some(NavLayoutAnim { t0: now, from_pos, from_stage: old_stage });
                } else {
                    u.nav_layout_anim = None;
                }
                u.nav_layout_paths = new_paths;
            }
            retarget_lens(u, &items, &route, !u.lens_init, is_top);
        }
    });
}

/// 选中切换过渡的缓出进度（0→1，三次缓出，无过冲）。
fn swap_ease(secs: f32) -> f32 {
    let t = (secs / NAV_SWAP_SECS as f32).clamp(0.0, 1.0);
    1.0 - (1.0 - t).powi(3)
}

/// 当前选中切换动画的缓出进度（-1 表示未在切换中），供玻璃透镜着色器做轻缩放。
pub(crate) fn swap_progress() -> f32 {
    with_ui(|u| {
        if u.nav_swap_active {
            swap_ease((u.now - u.nav_swap_t0).max(0.0) as f32)
        } else {
            -1.0
        }
    })
}


/// 选中项切换过渡用的纹理交叉淡化（直通 alpha 先转预乘插值再还原）。
fn blend_nav_tex(
    a: &crate::glass::NavContentTex,
    b: &crate::glass::NavContentTex,
    t: f32,
    signature: (u64, u64),
) -> Option<crate::glass::NavContentTex> {
    if a.width != b.width || a.height != b.height {
        return None;
    }
    let n = a.width as usize * a.height as usize * 4;
    if a.rgba.len() < n || b.rgba.len() < n {
        return None;
    }
    let k = t.clamp(0.0, 1.0);
    let mut out = Vec::with_capacity(n);
    for i in (0..n).step_by(4) {
        let a0 = a.rgba[i + 3] as f32 / 255.0;
        let b0 = b.rgba[i + 3] as f32 / 255.0;
        let oa = a0 + (b0 - a0) * k;
        if oa > 1e-4 {
            for c in 0..3 {
                let pa = a.rgba[i + c] as f32 * a0;
                let pb = b.rgba[i + c] as f32 * b0;
                out.push(((pa + (pb - pa) * k) / oa).clamp(0.0, 255.0).round() as u8);
            }
        } else {
            out.extend_from_slice(&[0, 0, 0]);
        }
        out.push((oa * 255.0).round().clamp(0.0, 255.0) as u8);
    }
    Some(crate::glass::NavContentTex {
        signature,
        width: a.width,
        height: a.height,
        rgba: out.into(),
    })
}

/// 视图可见的透镜状态签名：只有它变了才需要重建视图。透镜位置走 `AppState::nav_lens_pos`（`live_offset`），
/// `lift` 引起的尺寸/圆角/阴影变化走 `RetainedRegion` 隔离重算，两段淡入淡出 alpha 只供合成器 uniform，
/// 都不进入本签名，避免动画每帧整棵根视图重建。
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct LensViewSig {
    press_active: bool,
    dragging: bool,
    lens_releasing: bool,
    active_fill_visible: bool,
    layout_anim: bool,
    vertical: bool,
    /// 折射透镜视觉输入是否全部就绪（管线 + 捕获图标纹理，未齐前保持原生玻璃胶囊不闪切）。
    lens_ready: bool,
    /// Hash of the accent-coloring input (the selected item).
    accent: u64,
}

/// Accent-tint input that decides which nav item renders in the theme color: only the selected
/// item (when its resting fill is visible). Hover never recolors a whole item, and the press/drag
/// lens tint is clipped by the shader, so neither changes the view.
fn lens_visual_ready(s: &AppState) -> bool {
    crate::glass::lens_shader_ready() && s.lens_content.is_some()
}

fn lens_view_sig(u: &ShellUiState, sel_key: &str, lens_ready: bool) -> LensViewSig {
    LensViewSig {
        press_active: u.press_active,
        dragging: u.dragging,
        lens_releasing: u.lens_releasing,
        active_fill_visible: u.active_fill_visible,
        layout_anim: u.nav_layout_anim.is_some(),
        vertical: u.lens_vertical,
        lens_ready,
        accent: hash_of(&sel_key),
    }
}

/// 把当前透镜位置同步到 Live 与合成器读取的状态（`nav_lens_pos` 平移元素，`nav_lens_rect`
/// 供透镜着色器取尺寸，`nav_bar_rect` 是相对透镜原点的胶囊条矩形）。poll 与拖动处理器共用，
/// 这样不重建视图的帧里透镜也落在正确位置。
fn sync_lens_live(s: &mut AppState) {
    let store_build = s.ctx.store_build();
    let (left, top, w, h, vertical, lift) = with_ui_mut(|u| {
        let (left, top, w, h, _r) = lens_draw_rect(u);
        let is_top = u.nav_position == "top";
        let items = visible_items(store_build, &u.nav_visibility, &u.nav_order);
        let (sw, sh) = displayed_stage_size(u, items.len(), is_top, u.now);
        u.nav_bar_rect = [-8.0 - left, -8.0 - top, sw + 16.0, sh + 16.0];
        (left, top, w, h, u.lens_vertical, u.lens_lift)
    });
    let pos = [left, top];
    if s.nav_lens_pos.get() != pos {
        s.nav_lens_pos.set(pos);
    }
    s.nav_lens_neg.set([-left, -top]);
    s.nav_lens_stage_off.set([
        left + w * 0.5 - NAV_LENS_HOST_BOX * 0.5,
        top + h * 0.5 - NAV_LENS_HOST_BOX * 0.5,
    ]);
    if s.glass_on {
        invalidate_nav_lens_lift_regions(lift);
    }
    s.nav_lens_rect = [left, top, w, h];
    s.nav_lens_vertical = vertical;
}

/// 把布局动画的当前进度同步到每个导航项的 `live_offset` 与舞台/胶囊的 `live_width`/`live_height`。
/// 逐帧只更新这些 Live 值，不重建视图（整棵根视图不提交），由 Rune 原地重排/平移。
fn sync_nav_layout_live(s: &mut AppState, now: f64) -> bool {
    let store_build = s.ctx.store_build();
    let (sw, sh, offsets) = with_ui(|u| {
        let is_top = u.nav_position == "top";
        let items = visible_items(store_build, &u.nav_visibility, &u.nav_order);
        let (tw, th) = stage_size(items.len(), is_top);
        if let Some(anim) = &u.nav_layout_anim {
            let p = nav_layout_p(now - anim.t0);
            let stage = lerp_pos(anim.from_stage, [tw, th], p);
            let mut offsets = Vec::with_capacity(items.len());
            for (i, item) in items.iter().enumerate() {
                let to = item_pos2(i, is_top);
                let from = anim
                    .from_pos
                    .get(item.path)
                    .copied()
                    .unwrap_or_else(|| clamp_pos_in_stage(to, anim.from_stage));
                let disp = lerp_pos(from, to, p);
                offsets.push([disp[0] - to[0], disp[1] - to[1]]);
            }
            (stage[0], stage[1], offsets)
        } else {
            (tw, th, vec![[0.0, 0.0]; items.len()])
        }
    });
    let mut changed = false;
    for (i, live) in s.nav_item_offsets.iter().enumerate() {
        let v = offsets.get(i).copied().unwrap_or([0.0, 0.0]);
        if live.get() != v {
            live.set(v);
            changed = true;
        }
    }
    let (pw, ph) = (sw + 16.0, sh + 16.0);
    for (live, v) in [
        (&s.nav_stage_w, sw),
        (&s.nav_stage_h, sh),
        (&s.nav_pill_w, pw),
        (&s.nav_pill_h, ph),
    ] {
        if live.get() != v {
            live.set(v);
            changed = true;
        }
    }
    changed
}

/// 主指针键（鼠标左键）此刻是否还按着。按压/拖拽的两个看门狗（`tick_lens` 的 2.5s、`poll` 的 1.5s）
/// 据此区分"松开事件丢了"和"用户真的还按着"：只有键已经松开才允许结束按压态。
/// 否则一次按住较久的正常拖拽会被看门狗打断，胶囊被拉回选中项。
#[cfg(windows)]
fn primary_pointer_down() -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON};
    // SAFETY: 只读全局按键状态，不触碰其它内存
    unsafe { (GetAsyncKeyState(VK_LBUTTON as i32) as u16 & 0x8000) != 0 }
}

/// 查不到按键状态的平台按"还按着"处理：宁可多等，也不打断正常拖拽。
#[cfg(not(windows))]
fn primary_pointer_down() -> bool {
    true
}

pub fn poll(s: &mut AppState, now: f64, dt: f32, tx: &mut Tx) -> bool {
    let store_build = s.ctx.store_build();
    let route = s.route.clone();
    let lang_for_key = if s.glass_on { crate::i18n::current_lang() } else { String::new() };
    let layout_before = with_ui(|u| u.nav_layout_anim.is_some());
    if layout_before
        && s.glass_on
        && !crate::glass::lens_needs_backdrop(s.lens_bg.as_ref())
        && with_ui(|u| {
            u.nav_layout_anim
                .as_ref()
                .is_some_and(|a| now - a.t0 >= NAV_LAYOUT_SETTLE_SECS)
        })
    {
        // 布局动画结束：旧捕获纹理仍停留在旧格位，先切回原生玻璃体并重新捕获，避免透镜里闪回旧图标。
        s.lens_content = None;
        with_ui_mut(|u| {
            u.nav_content_key.clear();
            u.nav_capture_refresh_key.clear();
            u.nav_capture_refresh_at = 0.0;
            u.nav_capture_retry_at = 0.0;
        });
    }
    let lens_ready_now = lens_visual_ready(s);

    let (awake, sig_changed, lift_changed, has_active_nav, is_top, lpx, lpy, lw, lh, llift, lvertical, swap_began, capture_key_pre, layout_active, layout_live_dirty) = with_ui_mut(|u| {
        u.now = now;
        let layout_active_before = u.nav_layout_anim.is_some();
        if u.nav_position != "top" && u.nav_position != "left" {
            u.nav_position = "left".to_string();
        }
        let is_top = u.nav_position == "top";
        let items = visible_items(store_build, &u.nav_visibility, &u.nav_order);
        let has_active_nav = selected_nav_path_for(&items, &route).is_some();
        // 按压/拖拽 watchdog：Up 事件丢失（失焦/跨窗释放等）时 1.5s 强制结束按压态，避免 `awake` 永久为真
        // 导致 `poll` 每帧 `wake_after(ZERO)` 顶满 180Hz。
        // 只在鼠标左键确实已经松开时才触发：按住不动（哪怕超过 1.5s）是正常操作，不能打断。
        if (u.press_active || u.dragging) && u.press_t0 > 0.0 && now - u.press_t0 > 1.5
            && !primary_pointer_down()
        {
            u.press_active = false;
            u.dragging = false;
            u.lens_releasing = false;
            u.lens_tlift = 0.0;
            u.active_fill_visible = true;
            u.press_t0 = 0.0;
            let _ = retarget_lens_pos(u, &items, &route, is_top);
        }
        let lift_q_before = lens_lift_q(u.lens_lift);

        let sel_key = selected_nav_path_for(&items, &route).unwrap_or("");
        let mut swap_began = false;
        if u.last_route_for_lens != sel_key {
            let prev = std::mem::replace(&mut u.last_route_for_lens, sel_key.to_string());
            if !u.press_active && !u.dragging {
                retarget_lens(u, &items, &route, !u.lens_init, is_top);
            }
            // 选中项从一个侧栏选中项切到另一个：启动轻缩放交叉淡化过渡（同一主菜单的子页间切换不重播）。
            let is_nav = !sel_key.is_empty();
            let prev_is_nav = items.iter().any(|d| d.path == prev.as_str());
            if is_nav && prev_is_nav {
                u.nav_swap_active = true;
                u.nav_swap_t0 = now;
                u.nav_swap_path = sel_key.to_string();
                u.nav_swap_from = None;
                u.nav_swap_to = None;
                swap_began = true;
            }
        }
        if !u.lens_init {
            retarget_lens(u, &items, &route, true, is_top);
        }

        let (awake, _commit) = tick_lens(u, &items, &route, is_top, now, dt);
        let layout_active_after = u.nav_layout_anim.is_some();
        let (left, top, w, h, _r) = lens_draw_rect(u);
        // 透镜位置每帧都同步到合成器读取的胶囊条矩形（相对透镜原点）。
        let (sw, sh) = displayed_stage_size(u, items.len(), is_top, now);
        u.nav_bar_rect = [-8.0 - left, -8.0 - top, sw + 16.0, sh + 16.0];
        // Compare against the last committed signature instead of poll-entry state: input handlers
        // (press/hover) mutate `ShellUiState` before `poll` runs, so a before/after comparison
        // inside `poll` would miss them and hover/press accent changes would never refresh.
        let sig_now = lens_view_sig(u, sel_key, lens_ready_now);
        let sig_changed = u.last_lens_view_sig != Some(sig_now) || has_active_nav != u.lens_view_has_active;
        u.last_lens_view_sig = Some(sig_now);
        let lift_changed = lift_q_before != lens_lift_q(u.lens_lift);
        let capture_key_pre = if s.glass_on {
            // Lens-covered tint comes from the shader accent recolor, so the capture only depends
            // on which icons are drawn (selection/visibility), not on the drag target or hover.
            format!(
                "{}|{}|{}|{}|{}|{}|{}|{}",
                u.show_label as u8,
                is_top as u8,
                s.dark as u8,
                u.active_fill_visible as u8,
                s.font_key,
                lang_for_key,
                sel_key,
                items.iter().map(|d| d.path).collect::<Vec<_>>().join(",")
            )
        } else {
            String::new()
        };
        (awake, sig_changed, lift_changed, has_active_nav, is_top, left, top, w, h, u.lens_lift.clamp(0.0, 1.15), u.lens_vertical, swap_began, capture_key_pre, layout_active_after, layout_active_before || layout_active_after)
    });

    let layout_live_changed = if layout_live_dirty { sync_nav_layout_live(s, now) } else { false };

    if swap_began && s.glass_on {
        // 玻璃模式的可见图标来自透镜捕获纹理：记下旧纹理，等新捕获到位后交叉淡化。
        let prev_tex = s.lens_content.clone();
        with_ui_mut(|u| {
            u.nav_swap_from = prev_tex;
            if u.nav_swap_from.is_none() {
                u.nav_swap_active = false;
            }
        });
    }

    let prev_pos = s.nav_lens_pos.get();
    let pos_changed = (prev_pos[0] - lpx).abs() > 1e-4 || (prev_pos[1] - lpy).abs() > 1e-4;
    s.nav_lens_lift.snap(llift);
    s.nav_lens_pos.set([lpx, lpy]);
    s.nav_lens_neg.set([-lpx, -lpy]);
    s.nav_lens_stage_off.set([
        lpx + lw * 0.5 - NAV_LENS_HOST_BOX * 0.5,
        lpy + lh * 0.5 - NAV_LENS_HOST_BOX * 0.5,
    ]);
    s.nav_lens_rect = [lpx, lpy, lw, lh];
    s.nav_lens_vertical = lvertical;

    if awake {
        // 逐帧动画统一要"下一帧"：`ZERO` 让 Rune 按显示器刷新率节拍唤醒 poll（高刷屏不再被
        // 16ms 定时器钉在 ~60Hz，也不会和垂直同步错拍）。弹簧按 dt 步进，小 dt 下轨迹不变。
        tx.wake_after(Duration::ZERO);
    }
    let _ = is_top;

    // Content-refraction texture: capture the transparent `nav-visuals` subtree at 2x pt
    // (original `captureNavigationContent` canvas) whenever the visuals/layout change.
    let content_sig = s
        .lens_content
        .as_ref()
        .map(|c| (c.signature, c.width, c.height));
    let content_changed = with_ui_mut(|u| {
        if u.nav_content_seen != content_sig {
            u.nav_content_seen = content_sig;
            true
        } else {
            false
        }
    });

    let mut want_capture = false;
    let capture_key = capture_key_pre;
    if s.glass_on && !layout_active {
        let a2 = crate::glass::perf_a2();
        want_capture = with_ui_mut(|u| {
            // A2: while a capture callback is still pending, leave `nav_content_key` untouched so the
            // latest key is requested on the first poll after delivery instead of being dropped.
            if a2 {
                let in_flight = NAV_CAPTURE_IN_FLIGHT.with(std::cell::Cell::get);
                let since = NAV_CAPTURE_SINCE.with(std::cell::Cell::get);
                if in_flight && now - since < 1.5 {
                    return false;
                }
                if in_flight {
                    NAV_CAPTURE_IN_FLIGHT.with(|c| c.set(false));
                }
            }
            let requested = if u.nav_content_key != capture_key && now >= u.nav_capture_retry_at {
                u.nav_content_key = capture_key.clone();
                u.nav_capture_refresh_key.clear();
                u.nav_capture_refresh_at = now + 0.7;
                u.nav_capture_retry_at = 0.0;
                true
            } else if u.nav_content_key == capture_key
                && u.nav_capture_refresh_at > 0.0
                && now >= u.nav_capture_refresh_at
                && u.nav_capture_refresh_key != capture_key
            {
                u.nav_capture_refresh_key = capture_key.clone();
                u.nav_capture_refresh_at = 0.0;
                true
            } else {
                false
            };
            if requested && a2 {
                NAV_CAPTURE_IN_FLIGHT.with(|c| c.set(true));
                NAV_CAPTURE_SINCE.with(|c| c.set(now));
            }
            requested
        });
    }
    let capture_epoch = with_ui(|u| u.nav_layout_epoch);
    if want_capture {
        let key_for_event = capture_key;
        tx.capture_subtree_with(
            "nav-visuals",
            SubtreeCaptureOptions::new().scale(2.0),
            move |s: &mut AppState, result: Result<rune::Pixels, String>, tx: &mut Tx| match result {
                Ok(px) => {
                    if crate::glass::perf_a2() {
                        NAV_CAPTURE_IN_FLIGHT.with(|c| c.set(false));
                    }
                    let stale_layout = with_ui(|u| {
                        u.nav_layout_epoch != capture_epoch || u.nav_layout_anim.is_some()
                    });
                    if stale_layout {
                        tx.wake_after(Duration::from_millis(1));
                        return;
                    }
                    let signature = px.signature();
                    let (w, h) = px.size();
                    if let Some((tw, th, data)) = px.to_rgba() {
                        if tw > 0 && th > 0 && data.len() >= tw as usize * th as usize * 4 {
                            let tex = crate::glass::NavContentTex {
                                signature,
                                width: tw,
                                height: th,
                                rgba: data.into(),
                            };
                            let staged = with_ui_mut(|u| {
                                if u.nav_swap_active && u.nav_swap_from.is_some() {
                                    let dims_ok = u
                                        .nav_swap_from
                                        .as_ref()
                                        .is_some_and(|f| f.width == tex.width && f.height == tex.height);
                                    if dims_ok {
                                        u.nav_swap_to = Some(tex.clone());
                                        return true;
                                    }
                                }
                                false
                            });
                            if !staged {
                                s.lens_content = Some(tex);
                            }
                        }
                    }
                    let _ = (w, h);
                    tx.wake_after(Duration::from_millis(1));
                }
                Err(_) => {
                    if crate::glass::perf_a2() {
                        NAV_CAPTURE_IN_FLIGHT.with(|c| c.set(false));
                    }
                    with_ui_mut(|u| {
                        if u.nav_content_key == key_for_event {
                            u.nav_content_key.clear();
                        }
                        u.nav_capture_retry_at = tx.clock() + 0.08;
                    });
                    tx.wake_after(Duration::from_millis(80));
                }
            },
        );
    }

    // ---- Selected-item swap (glass: lens content texture crossfade + shader scale-in) ----
    let glass_on = s.glass_on;
    let mut swap_assign: Option<crate::glass::NavContentTex> = None;
    let mut swap_done = false;
    let swap_busy = with_ui_mut(|u| {
        if !u.nav_swap_active {
            return false;
        }
        let elapsed = (now - u.nav_swap_t0).max(0.0);
        if elapsed >= NAV_SWAP_SECS {
            u.nav_swap_active = false;
            u.nav_swap_from = None;
            swap_done = true;
            if glass_on {
                swap_assign = u.nav_swap_to.take();
            } else {
                u.nav_swap_to = None;
            }
            return false;
        }
        if !glass_on {
            return true;
        }
        let (Some(from), Some(to)) = (u.nav_swap_from.as_ref(), u.nav_swap_to.as_ref()) else {
            return true;
        };
        let ease = swap_ease(elapsed as f32);
        u.nav_swap_frame = u.nav_swap_frame.wrapping_add(1);
        match blend_nav_tex(from, to, ease, (0x4E41_5653_5741_5000, u.nav_swap_frame)) {
            Some(tex) => {
                swap_assign = Some(tex);
                true
            }
            None => {
                u.nav_swap_active = false;
                u.nav_swap_from = None;
                swap_assign = u.nav_swap_to.take();
                false
            }
        }
    });
    let mut swap_updated = swap_done;
    if let Some(tex) = swap_assign {
        s.lens_content = Some(tex);
        swap_updated = true;
    }
    if swap_busy {
        tx.wake_after(Duration::ZERO);
    }

    // 只有视图可见的状态变了才提交（提交 = 整棵树重建）。玻璃模式下透镜位置走 Live 偏移、
    // lift 尺寸/阴影走 RetainedRegion 隔离重算、内容交叉淡化由合成器读 `lens_content` 完成。
    let swap_view = (swap_busy || swap_done) && !glass_on;
    // 玻璃模式 lift 的尺寸/阴影/透镜都在 RetainedRegion + Live 偏移里，失效区域即可（零主视图提交）；
    // 非玻璃模式实色块与染色层在主视图里，lift 变化需要提交重建。
    let lift_regions_invalidated = s.glass_on && invalidate_nav_lens_lift_regions(llift);
    let lift_region_fallback = lift_changed && has_active_nav && !lift_regions_invalidated;
    let a2 = crate::glass::perf_a2();
    // A2: capture requests are latched by `latch_requests` before and independently of commit and
    // submitted on the next presented frame, so requesting a capture must not force a root commit.
    // The callback writes `s.lens_content` and wakes a non-commit drawn frame that runs the compositor
    // (glass lens effect slots set compositor markers, which forbid unchanged-skip).
    let changed = sig_changed || (want_capture && !a2) || swap_view || lift_region_fallback;
    if !changed && (pos_changed || lift_changed || layout_live_changed || swap_busy || swap_updated || content_changed || (a2 && want_capture)) {
        tx.live_only();
    }
    changed
}

fn stage_drag(s: &mut AppState, d: &mut rune::Drag, tx: &mut Tx) {
    let store_build = s.ctx.store_build();
    let is_top = with_ui(|u| u.nav_position == "top");
    let vertical = !is_top;
    let items = with_ui(|u| visible_items(store_build, &u.nav_visibility, &u.nav_order));
    let n = items.len();
    if n == 0 {
        return;
    }
    let first_center: f32 = 24.0;
    let last_center: f32 = 24.0 + (n as f32 - 1.0) * NAV_STEP;
    let now_t = tx.clock();

    match d.phase {
        Phase::Down => {
            let (along, cross) = if vertical { (d.start_y, d.start_x) } else { (d.start_x, d.start_y) };
            if along < 0.0 || cross < 0.0 || cross > NAV_LENS_SIZE {
                return;
            }
            let slot = (along / NAV_STEP).floor();
            let within = along - slot * NAV_STEP;
            if slot < 0.0 || within < 0.0 || within > NAV_LENS_SIZE {
                return;
            }
            let idx = (slot as usize).min(n - 1);
            let path = items[idx].path.to_string();
            let (px, py) = item_pos(idx, is_top);

            with_ui_mut(|u| {
                u.active_fill_visible = false;
                u.press_active = true;
                u.press_t0 = now_t;
                u.nav_layout_anim = None;
                u.press_path = path.clone();
                u.press_start_x = d.start_x;
                u.press_start_y = d.start_y;
                u.dragging = false;
                u.drag_target = path;
                u.lens_vertical = vertical;

                u.drag_origin_x = px;
                u.drag_origin_y = py;
                u.drag_start_x = d.start_x;
                u.drag_start_y = d.start_y;
                if !u.lens_init {
                    u.lens_init = true;
                    u.lens_px = px;
                    u.lens_py = py;
                    u.lens_lift = 0.0;
                    u.lens_vlift = 0.0;
                }
                u.lens_vx = 0.0;
                u.lens_vy = 0.0;
                u.lens_tx = px;
                u.lens_ty = py;
                u.lens_tlift = 1.0;
                u.lens_releasing = false;
            });
            tx.wake_after(Duration::ZERO);
        }
        Phase::Move => {
            let mut drag_now = false;
            let mut activated = false;
            with_ui_mut(|u| {
                if !u.press_active {
                    return;
                }
                u.press_t0 = now_t;
                if !u.dragging {
                    let dist = (d.dx * d.dx + d.dy * d.dy).sqrt();
                    if dist > NAV_DRAG_MOVE_ACTIVATE_PX {
                        u.dragging = true;
                        activated = true;
                    }
                }
                if !u.dragging {
                    return;
                }

                // `d.dx`/`d.dy` are cumulative window-point travel since press (element-independent):
                // anchoring to the pressed button's slot preserves the pre-activation travel 1:1.
                let mut tx_pos = u.drag_origin_x + if vertical { 0.0 } else { d.dx };
                let mut ty_pos = u.drag_origin_y + if vertical { d.dy } else { 0.0 };

                let center_along = (if vertical { ty_pos } else { tx_pos }) + 24.0;
                let min_c: f32 = first_center.min(last_center);
                let max_c: f32 = first_center.max(last_center);
                let clamped_center = center_along.clamp(min_c, max_c);
                if vertical {
                    ty_pos = clamped_center - 24.0;
                } else {
                    tx_pos = clamped_center - 24.0;
                }

                u.lens_px = tx_pos;
                u.lens_py = ty_pos;
                u.lens_tx = tx_pos;
                u.lens_ty = ty_pos;
                u.lens_vx = 0.0;
                u.lens_vy = 0.0;
                u.lens_tlift = 1.0;
                u.lens_vertical = vertical;
                u.lens_releasing = false;

                let mut nearest = 0usize;
                let mut best = f32::INFINITY;
                for i in 0..n {
                    let c = 24.0 + i as f32 * NAV_STEP;
                    let dist = (c - clamped_center).abs();
                    if dist < best {
                        best = dist;
                        nearest = i;
                    }
                }
                let new_target = items[nearest].path.to_string();
                u.drag_target = new_target;
                drag_now = true;
            });
            if drag_now {
                // 透镜位置走 Live 偏移：拖动中的每次指针移动只平移、不重建视图（着色窗口随
                // 透镜实时移动，换目标项也不需要重建）；只有 `dragging` 刚翻转的那一帧要提交。
                sync_lens_live(s);
                if !activated {
                    tx.live_only();
                }
                tx.wake_after(Duration::ZERO);
            }
        }
        Phase::Up => {
            let mut navigate_to: Option<String> = None;
            with_ui_mut(|u| {
                if !u.press_active {
                    return;
                }
                let cancelled = d.cancelled();
                let current_route = s.route.clone();
                let cur_pathname = route_pathname(&current_route).to_string();
                let fallback_target = selected_nav_path_for(&items, &current_route).unwrap_or("");

                let chosen_path = if u.dragging {
                    let current_center = if vertical { u.lens_py + 24.0 } else { u.lens_px + 24.0 };
                    // Select nearest item to the actual released lens position; no velocity fling
                    // projection so a fast short flick cannot jump several buttons past the finger.
                    let mut best = f32::INFINITY;
                    let mut chosen_idx = 0usize;
                    for i in 0..n {
                        let c = 24.0 + i as f32 * NAV_STEP;
                        let dist = (c - current_center).abs();
                        if dist < best {
                            best = dist;
                            chosen_idx = i;
                        }
                    }
                    items[chosen_idx].path.to_string()
                } else {
                    u.press_path.clone()
                };

                if !cancelled && chosen_path != cur_pathname {
                    navigate_to = Some(chosen_path.clone());
                }

                // Place lens target at chosen item rect (on cancel return to actual route item),
                // start release shrink & selected bg fade-in.
                let target_lookup = if cancelled { fallback_target } else { chosen_path.as_str() };
                if let Some(ci) = items
                    .iter()
                    .position(|it| it.path == target_lookup)
                    .or_else(|| items.iter().position(|it| it.path == chosen_path))
                {
                    let (cx, cy) = item_pos(ci, is_top);
                    u.lens_tx = cx;
                    u.lens_ty = cy;
                }
                u.press_active = false;
                u.dragging = false;
                u.lens_vx = 0.0;
                u.lens_vy = 0.0;
                u.active_fill_visible = true;
                u.lens_vertical = vertical;
                u.lens_tlift = 1.0;
                u.lens_releasing = true;
                u.lens_release_t0 = now_t;
            });

            if let Some(target) = navigate_to {
                s.navigate(&target);
                tx.scroll_to_instant("app-main-scroll", 0.0, 0.0);
            }
            tx.wake_after(Duration::ZERO);
        }
    }
}

fn nav_icon(name: &str, size: f32, stroke_scale: f32, color: Color, filled: bool) -> El {
    // 空心/实心同款：Heroicons v2 Outline ↔ Solid 成对图标，选中时切 Solid 实心。
    if filled {
        let solid: &'static rune::Icon = match name {
            "Home" => &icons::HiHome,
            "Cpu" => &icons::HiCpuChip,
            "Wrench" => &icons::HiWrench,
            "Package" => &icons::HiCube,
            "TrendingUp" => &icons::HiArrowTrendingUp,
            "Settings2" => &icons::HiAdjustmentsHorizontal,
            "Music" => &icons::HiMusicalNote,
            "LayoutGrid" => &icons::HiSquares2X2,
            "Settings" => &icons::HiCog6Tooth,
            _ => &icons::HiCog6Tooth,
        };
        return icon(solid, size).color(color).transition(rune::Transition::none());
    }
    let outline: &'static rune::Icon = match name {
        "Home" => &icons::HiOutlineHome,
        "Cpu" => &icons::HiOutlineCpuChip,
        "Wrench" => &icons::HiOutlineWrench,
        "Package" => &icons::HiOutlineCube,
        "TrendingUp" => &icons::HiOutlineArrowTrendingUp,
        "Settings2" => &icons::HiOutlineAdjustmentsHorizontal,
        "Music" => &icons::HiOutlineMusicalNote,
        "LayoutGrid" => &icons::HiOutlineSquares2X2,
        "Settings" => &icons::HiOutlineCog6Tooth,
        _ => &icons::HiOutlineCog6Tooth,
    };
    icon(outline, size)
        .icon_stroke_scale(stroke_scale)
        .color(color)
        .transition(rune::Transition::none())
}

#[derive(Clone, Copy)]
enum IconFx {
    None,
    Swap { t: f32, from_fg: Color, from_filled: bool, to_fg: Color, to_filled: bool },
}

/// 两层图标原地交叉淡化：旧图淡出，新图 0.85→1 轻缩放淡入（逐帧驱动，禁用 Rune 自带过渡）。
fn icon_crossfade(a: El, b: El, size: f32, e: f32) -> El {
    let e = e.clamp(0.0, 1.0);
    el().size(size, size)
        .transition(rune::Transition::none())
        .child(
            a.opacity(1.0 - e)
                .opacity_motion(rune::Anim::INSTANT)
                .transition(rune::Transition::none())
                .pin(Some(0.0), Some(0.0), None, None),
        )
        .child(
            b.opacity(e)
                .opacity_motion(rune::Anim::INSTANT)
                .scale(0.85 + 0.15 * e)
                .scale_motion(rune::Anim::INSTANT)
                .transition(rune::Transition::none())
                .pin(Some(0.0), Some(0.0), None, None),
        )
}

fn custom_nav_icon(
    kind: u8,
    size: f32,
    glass_on: bool,
    dark: bool,
    is_active: bool,
    use_accent: bool,
    fg: Color,
    fx: IconFx,
) -> El {
    let (key, bytes): (&str, &[u8]) = match (kind, dark) {
        (1, true) => ("nav-df-dark", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/deltaforce-dark.webp")) as &[u8]),
        (1, false) => ("nav-df-light", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/deltaforce-light.webp")) as &[u8]),
        (2, true) => ("nav-steam-dark", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/Steam-dark-cropped.webp")) as &[u8]),
        (2, false) => ("nav-steam-light", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/Steam-light-cropped.webp")) as &[u8]),
        (3, true) => ("nav-epic-dark", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/epic-games-dark.webp")) as &[u8]),
        (3, false) => ("nav-epic-light", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/epic-games.webp")) as &[u8]),
        (4, true) => ("nav-mc-dark", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/minecraft-dark.webp")) as &[u8]),
        _ => ("nav-mc-light", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/minecraft-light.webp")) as &[u8]),
    };

    if let Some(px) = crate::images::ImgCache::global().and_then(|c| c.bytes(key, &bytes[..], 64.0)) {
        if !glass_on {
            if let IconFx::Swap { t, from_fg, to_fg, .. } = fx {
                let a = el().size(size, size).pixels_fit(&px, SurfaceFit::Fit).pixels_tint(from_fg);
                let b = el().size(size, size).pixels_fit(&px, SurfaceFit::Fit).pixels_tint(to_fg);
                return icon_crossfade(a, b, size, t);
            }
            // CSS mask-image with background-color: currentColor (sidebar.tsx lines 111-127).
            let base = el().size(size, size).pixels_fit(&px, SurfaceFit::Fit);
            return base.pixels_tint(fg).transition(rune::Transition::none());
        }
        let base = el().size(size, size).pixels_fit(&px, SurfaceFit::Fit);
        if use_accent {
            // Active / hovered item: theme-colored mask (matches the non-glass mask-image look).
            return base.pixels_tint(fg).transition(rune::Transition::none());
        }
        if is_active {
            return base;
        }
        return base.grayscale(0.3).opacity(0.7);
    }

    // Fallback vector icon while image cache is warming up.
    let fallback = match kind {
        1 => &icons::Crosshair,
        4 => &icons::Gamepad2,
        _ => &icons::Gamepad2,
    };
    icon(fallback, size).color(fg)
}

fn nav_item_el(
    item: NavDef,
    is_active: bool,
    use_accent: bool,
    glass_on: bool,
    dark: bool,
    icon_color: Color,
    accent: Color,
    show_label: bool,
    label: String,
    hover_fill: Option<Color>,
    swap_t: f32,
    swap_incoming: bool,
    swap_on: bool,
) -> El {
    let fg = if use_accent { accent } else { icon_color };
    // 玻璃模式下选中项也用描边图标（颜色已切主题色）：实心 Heroicon 在捕获/染色链路里
    // 取不到有效亮度，透镜盖住选中格时会显示成空白；描边版在捕获层里有正常像素。
    let filled_target = is_active && use_accent && !glass_on;
    // 轻缩放交叉淡化只在非玻璃模式由实时图标层播放（玻璃模式走透镜捕获纹理 + 着色器缩放）。
    let fx = if !glass_on && swap_on && swap_incoming && filled_target {
        IconFx::Swap {
            t: swap_t,
            from_fg: if use_accent { accent } else { icon_color },
            from_filled: false,
            to_fg: accent,
            to_filled: true,
        }
    } else {
        IconFx::None
    };

    let icon_el = if item.custom_kind != 0 {
        // 自定义图片图标保持原样：选中仅换主题色/取消置灰，不换实心图。
        custom_nav_icon(item.custom_kind, item.custom_size, glass_on, dark, is_active, use_accent, fg, fx)
    } else {
        match fx {
            IconFx::None => nav_icon(item.icon_name, 20.0, 2.2 / 1.5, fg, filled_target),
            IconFx::Swap { t, from_fg, from_filled, to_fg, to_filled } => {
                let a = nav_icon(item.icon_name, 20.0, 2.2 / 1.5, from_fg, from_filled);
                let b = nav_icon(item.icon_name, 20.0, 2.2 / 1.5, to_fg, to_filled);
                icon_crossfade(a, b, 20.0, t)
            }
        }
    };
    let visual = if show_label {
        col()
            .size(48.0, 48.0)
            .items_center()
            .justify_center()
            .gap(2.0)
            .child(icon_el)
            .child(
                text(label.clone())
                    .font(ts_lh(10.0, 500.0, 11.0))
                    .color(fg)
                    .max_w(46.0)
                    .truncate(),
            )
    } else {
        row().size(48.0, 48.0).center().child(icon_el)
    };

    let mut item_el = el()
        .size(48.0, 48.0)
        .radius(24.0)
        .continuous_corners()
        .transition(rune::Transition::none());
    if let Some(hover_color) = hover_fill {
        item_el = item_el
            .hit()
            .fill(Color::TRANSPARENT)
            .hover_fill(hover_color)
            .hover_motion(Curve::tween(0.16, Easing::EASE), Curve::tween(0.14, Easing::EASE));
    }
    item_el.child(visual)
}

fn hash_of<T: std::hash::Hash>(v: &T) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// Decode-ready bits for the custom raster nav icons (`custom_nav_icon` falls back to a vector icon
/// until `ImgCache` decodes the webp). Included in the memo version so a finished decode rebuilds once.
fn custom_icon_ready_mask(dark: bool) -> u8 {
    let Some(cache) = crate::images::ImgCache::global() else {
        return 0;
    };
    let specs: [(&str, &[u8]); 4] = if dark {
        [
            ("nav-df-dark", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/deltaforce-dark.webp")) as &[u8]),
            ("nav-steam-dark", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/Steam-dark-cropped.webp")) as &[u8]),
            ("nav-epic-dark", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/epic-games-dark.webp")) as &[u8]),
            ("nav-mc-dark", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/minecraft-dark.webp")) as &[u8]),
        ]
    } else {
        [
            ("nav-df-light", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/deltaforce-light.webp")) as &[u8]),
            ("nav-steam-light", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/tools/Steam-light-cropped.webp")) as &[u8]),
            ("nav-epic-light", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/epic-games.webp")) as &[u8]),
            ("nav-mc-light", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/minecraft-light.webp")) as &[u8]),
        ]
    };
    let mut mask = 0u8;
    for (i, (key, bytes)) in specs.into_iter().enumerate() {
        if cache.bytes(key, bytes, 64.0).is_some() {
            mask |= 1 << i;
        }
    }
    mask
}

/// WGSL refraction lens slot (effect marker) at the lens rect, mounted above the nav visuals: the
/// shader covers the live icons and composites the captured tinted content. Cached wallpapers use
/// the `lens_bg` texture; live backdrops (video/solid/MR) use the shader's procedural glass body.
fn nav_lens_slot_el(s: &AppState) -> El {
    let need_backdrop = crate::glass::lens_needs_backdrop(s.lens_bg.as_ref());
    if LAST_LENS_NEED_BACKDROP.with(|c| c.get()) != Some(need_backdrop) {
        LAST_LENS_NEED_BACKDROP.with(|c| c.set(Some(need_backdrop)));
        nav_lens_slot_region().token().invalidate();
    }
    nav_lens_slot_region()
        .view("nav-lens-slot-region", move |s: &AppState, _cx: &mut Cx<AppState>| {
            let (_left, _top, w, h, r) = with_ui(|u| lens_draw_rect(u));
            lens_slot(
                el()
                    .key("nav-lens-slot")
                    .pixel_snap(false)
                    .pin(
                        Some((NAV_LENS_HOST_BOX - w) * 0.5),
                        Some((NAV_LENS_HOST_BOX - h) * 0.5),
                        None,
                        None,
                    )
                    .size(w, h)
                    .radius(r)
                    .transition(rune::Transition::none())
                    .instant_changes(),
                MARK_NAV_LENS,
                [w, h, r, 0.0],
                true,
                crate::glass::lens_needs_backdrop(s.lens_bg.as_ref()),
                rgba(255, 255, 255, 0.0),
            )
            .inert()
        })
        .key("nav-lens-slot-host")
        .pin(Some(0.0), Some(0.0), None, None)
        .live_offset(&s.nav_lens_stage_off)
        .size(NAV_LENS_HOST_BOX, NAV_LENS_HOST_BOX)
}

/// A2 memo bypass for states whose `El` still interpolates per-frame floats without a discrete
/// version input (layout reflow positions, non-glass selection crossfade). NOTE: lens lift must NOT
/// toggle this bypass — switching between the memo wrapper and the raw view root swaps the tree
/// root, unmounts `nav-stage`, and cancels the active press/drag gesture. Lift-dependent lens
/// geometry instead rides `memo_version`'s `lift_q` hash below.
pub(crate) fn memo_bypass(s: &AppState) -> bool {
    let glass_on = s.glass_on;
    let bypass = with_ui(|u| u.nav_layout_anim.is_some() || (!glass_on && u.nav_swap_active));
    if bypass {
        SIDEBAR_MEMO_EPOCH.with(|c| c.set(c.get().wrapping_add(1)));
    }
    bypass
}

/// A2 sidebar memo version: only discrete/theme/settings inputs that determine `view_inner`'s `El`.
/// Never hashes clock or lens-position floats or window size (`view_inner` root is `w_full().h_full()`
/// + flex centering, so window resize re-centers via relayout without rebuilding). Quantized lens
/// lift is included only for the modes whose lens size/tint layer lives in the main view (non-glass
/// and live-backdrop glass); cached-wallpaper glass keeps lift inside RetainedRegions + Live offsets.
pub(crate) fn memo_version(s: &AppState) -> u64 {
    let store_build = s.ctx.store_build();
    let accent = (
        s.accent.r.to_bits(),
        s.accent.g.to_bits(),
        s.accent.b.to_bits(),
        s.accent.a.to_bits(),
    );
    let glass_blur = s.glass_blur.to_bits();
    let route_path = route_pathname(&s.route);
    let lang = crate::i18n::current_lang();
    let font_key = s.font_key.as_str();
    let need_bg_backdrop = crate::glass::lens_needs_backdrop(s.lens_bg.as_ref());
    // 非玻璃模式的实色块与染色层是主视图里的普通元素，lift 变化必须让 memo 失效重建；
    // 玻璃模式（含视频/实时背景）的 lift 全在 RetainedRegion + Live 偏移里，不进版本哈希。
    let lift_q = if !s.glass_on {
        with_ui(|u| lens_lift_q(u.lens_lift))
    } else {
        0
    };
    let custom_icons = custom_icon_ready_mask(s.dark);
    let epoch = SIDEBAR_MEMO_EPOCH.with(std::cell::Cell::get);
    let ui_h = with_ui(|u| {
        let mut vis: Vec<(&str, bool)> = u
            .nav_visibility
            .iter()
            .map(|(k, v)| (k.as_str(), *v))
            .collect();
        vis.sort_unstable_by(|a, b| a.0.cmp(b.0));
        // Hover never recolors a whole nav item (only the clipped lens tints on press/drag), so
        // `nav_hovered` is not a view input.
        hash_of(&(
            u.nav_position == "top",
            u.show_label,
            u.active_fill_visible,
            u.press_active || u.dragging,
            &u.nav_order,
            &vis,
            &u.nav_layout_paths,
            u.nav_layout_anim.is_some(),
        ))
    });
    hash_of(&(
        epoch,
        (store_build, s.dark, accent, s.glass_on, glass_blur),
        (route_path, lang.as_str(), font_key),
        (need_bg_backdrop, lens_visual_ready(s), lift_q, custom_icons, ui_h),
    ))
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    view_inner(s)
}

/// Sidebar `El` builder without `Cx` (`sidebar::view` ignores `_cx`), shared by fallback and memo.
pub(crate) fn view_inner(s: &AppState) -> El {
    let pal: Pal = s.pal();
    let dark = pal.dark;
    let glass_on = s.glass_on;
    // 图片/预设壁纸且折射透镜管线已就绪：走 WGSL 折射透镜。
    // 管线仍在后台编译的短暂窗口（lens_pending）：用 Rune 原生 backdrop_blur + 与透镜静止态相同的
    // rest_fill 底色画同位置玻璃胶囊，主题色图标由下方普通图标层直接绘制（use_accent=true），
    // 使进主页第一帧的选中底色就是最终玻璃底色，管线就绪切回时不发生灰底→玻璃底的跳色。
    let layout_anim_active = with_ui(|u| u.nav_layout_anim.is_some());
    let needs_bg_backdrop = crate::glass::lens_needs_backdrop(s.lens_bg.as_ref());
    let lens_ready = lens_visual_ready(s);
    // 布局动画期间导航项在移动，旧的捕获纹理已经对不上格位：先用原生玻璃体 + 实时图标层，
    // 动画结束再重新捕获并切回折射透镜。
    let lens_glass = glass_on && lens_ready && !needs_bg_backdrop && !layout_anim_active;
    let lens_pending = glass_on && (!lens_ready || (layout_anim_active && !needs_bg_backdrop));
    let accent = pal.accent;
    let icon_color = if dark { rgba(255, 255, 255, 0.8) } else { rgba(0, 0, 0, 0.75) };
    let plain_state_bg = if dark { hex(0x333333) } else { hex(0xE8E8E8) };
    let hover_fill = if glass_on { rgba(255, 255, 255, 0.09) } else { plain_state_bg };

    let store_build = s.ctx.store_build();
    let route = s.route.clone();

    struct Prepared {
        items: Vec<NavDef>,
        item_positions: Vec<[f32; 2]>,
        item_offsets: Vec<[f32; 2]>,
        is_top: bool,
        show_label: bool,
        stage_w: f32,
        stage_h: f32,
        pill_w: f32,
        pill_h: f32,
        lens_left: f32,
        lens_top: f32,
        lens_w: f32,
        lens_h: f32,
        lens_r: f32,
        lens_lift: f32,
        active_fill_visible: bool,
        hover_suppressed: bool,
        actives: Vec<bool>,
        swap_t: f32,
        swap_path: String,
    }

    let p: Prepared = with_ui_mut(|u| {
        let is_top = u.nav_position == "top";
        let items = visible_items(store_build, &u.nav_visibility, &u.nav_order);
        let target_paths: Vec<String> = items.iter().map(|d| d.path.to_string()).collect();
        if u.nav_layout_paths.is_empty() {
            u.nav_layout_paths = target_paths;
            u.nav_layout_anim = None;
        }

        let (sw_t, sh_t) = stage_size(items.len(), is_top);
        let item_positions: Vec<[f32; 2]> = (0..items.len()).map(|i| item_pos2(i, is_top)).collect();
        let (item_offsets, sw, sh) = if let Some(anim) = &u.nav_layout_anim {
            let p = nav_layout_p(u.now - anim.t0);
            let stage = lerp_pos(anim.from_stage, [sw_t, sh_t], p);
            let mut offsets = Vec::with_capacity(items.len());
            for (i, item) in items.iter().enumerate() {
                let to = item_positions[i];
                let from = anim.from_pos.get(item.path).copied().unwrap_or_else(|| clamp_pos_in_stage(to, anim.from_stage));
                let disp = lerp_pos(from, to, p);
                offsets.push([disp[0] - to[0], disp[1] - to[1]]);
            }
            (offsets, stage[0], stage[1])
        } else {
            (vec![[0.0, 0.0]; items.len()], sw_t, sh_t)
        };
        let (pw, ph) = (sw + 16.0, sh + 16.0);

        let (lens_left, lens_top, lens_w, lens_h, lens_r) = lens_draw_rect(u);

        let selected_path = selected_nav_path_for(&items, &route);
        let mut actives = Vec::with_capacity(items.len());
        for item in items.iter() {
            actives.push(selected_path == Some(item.path));
        }

        let active_idx = selected_path.and_then(|sp| items.iter().position(|d| d.path == sp));
        u.lens_view_has_active = selected_path.is_some();

        // Lens shader geometry (latest view layout, read directly by the compositor on this thread):
        // pill bar relative to lens origin for `glass()` inside/rim, and the stage rect of nav
        // visuals for the captured content-refraction layer.
        u.nav_bar_rect = [-8.0 - lens_left, -8.0 - lens_top, pw, ph];
        u.nav_bar_radius = 24.0_f32.min(pw * 0.5).min(ph * 0.5);
        u.nav_active_local = active_idx
            .and_then(|i| {
                let to = item_positions.get(i)?;
                let off = item_offsets.get(i)?;
                Some([to[0] + off[0], to[1] + off[1]])
            })
            .unwrap_or([0.0, 0.0]);
        let active_fill_visible = u.active_fill_visible;
        // 选中项切换的轻缩放交叉淡化靠 active_item 矩形定位选中项内容；stage 布局几乎不变，
        // 不能只在 on_layout_tx 里更新，否则切换选中项后仍是旧矩形，缩放会作用到旧位置。
        u.nav_active_item_rect = if active_fill_visible && active_idx.is_some() {
            let [lx, ly] = u.nav_active_local;
            let [rx, ry, _, _] = u.nav_content_rect;
            [rx + lx, ry + ly, 48.0, 48.0]
        } else {
            [0.0, 0.0, 0.0, 0.0]
        };

        // 非玻璃模式的选中切换过渡：逐帧缓出进度驱动实时图标层的交叉淡化与轻缩放。
        let swap_live = u.nav_swap_active && !glass_on;
        let swap_t = if swap_live {
            swap_ease((u.now - u.nav_swap_t0).max(0.0) as f32)
        } else {
            1.0
        };
        let swap_path = if swap_live { u.nav_swap_path.clone() } else { String::new() };

        Prepared {
            items,
            item_positions,
            item_offsets,
            is_top,
            show_label: u.show_label,
            stage_w: sw,
            stage_h: sh,
            pill_w: pw,
            pill_h: ph,
            lens_left,
            lens_top,
            lens_w,
            lens_h,
            lens_r,
            lens_lift: u.lens_lift.clamp(0.0, 1.15),
            active_fill_visible,
            hover_suppressed: u.press_active || u.dragging,
            actives,
            swap_t,
            swap_path,
        }
    });

    let has_active_nav = p.actives.iter().any(|&a| a);
    for (i, live) in s.nav_item_offsets.iter().enumerate() {
        let v = p.item_offsets.get(i).copied().unwrap_or([0.0, 0.0]);
        if live.get() != v {
            live.set(v);
        }
    }
    if s.nav_stage_w.get() != p.stage_w {
        s.nav_stage_w.set(p.stage_w);
    }
    if s.nav_stage_h.get() != p.stage_h {
        s.nav_stage_h.set(p.stage_h);
    }
    if s.nav_pill_w.get() != p.pill_w {
        s.nav_pill_w.set(p.pill_w);
    }
    if s.nav_pill_h.get() != p.pill_h {
        s.nav_pill_h.set(p.pill_h);
    }
    s.nav_lens_lift.snap(p.lens_lift);
    s.nav_lens_stage_off.set([
        p.lens_left + p.lens_w * 0.5 - NAV_LENS_HOST_BOX * 0.5,
        p.lens_top + p.lens_h * 0.5 - NAV_LENS_HOST_BOX * 0.5,
    ]);
    s.nav_lens_neg.set([-p.lens_left, -p.lens_top]);
    LAST_LENS_LIFT_Q.with(|c| c.set(lens_lift_q(p.lens_lift)));

    let (sw_t, sh_t) = stage_size(p.items.len(), p.is_top);
    let mut stage = el()
        .key("nav-stage")
        .size(sw_t, sh_t)
        .live_width(&s.nav_stage_w)
        .live_height(&s.nav_stage_h)
        .on_drag(stage_drag)
        .on_layout_tx(|_s: &mut AppState, r: [f32; 4], tx: &mut rune::Tx| {
            with_ui_mut(|u| {
                u.nav_content_rect = r;
                if u.active_fill_visible && u.lens_view_has_active {
                    let [lx, ly] = u.nav_active_local;
                    u.nav_active_item_rect = [r[0] + lx, r[1] + ly, 48.0, 48.0];
                } else {
                    u.nav_active_item_rect = [0.0, 0.0, 0.0, 0.0];
                }
            });
            tx.live_only();
        });

    // 1) Lens shadow (glass) / solid selected+press background (non-glass), below nav visuals.
    if (lens_glass || lens_pending) && has_active_nav {
        // Soft drop shadow under the lens (sidebar.tsx: 0 (6+7*lift) (16+12*lift) rgba(0,0,0,0.16+0.22*lift)).
        // 固定尺寸宿主 + 区域隔离重算：lift 改变宽高/圆角/阴影时只重算本子树，外层由 Live 偏移平移。
        stage = stage.child(
            nav_lens_shadow_region()
                .view("nav-lens-shadow-region", move |s: &AppState, _cx: &mut Cx<AppState>| {
                    let lift = with_ui(|u| u.lens_lift).clamp(0.0, 1.15);
                    let scale = 1.0 + NAV_LENS_PRESS_GROWTH * lift;
                    let w = NAV_LENS_SIZE * scale;
                    let h = NAV_LENS_SIZE * scale;
                    el()
                        .key("nav-lens-shadow")
                        .instant_changes()
                        .transition(rune::Transition::none())
                        .pixel_snap(false)
                        .pin(
                            Some((NAV_LENS_HOST_BOX - w) * 0.5),
                            Some((NAV_LENS_HOST_BOX - h) * 0.5),
                            None,
                            None,
                        )
                        .size(w, h)
                        .radius(24.0 * scale)
                        .continuous_corners()
                        .fill(if s.pal().dark { rgba(255, 255, 255, 0.05) } else { rgba(255, 255, 255, 0.18) })
                        .box_shadow(Shadow {
                            x: 0.0,
                            y: 6.0 + 7.0 * lift,
                            blur: 16.0 + 12.0 * lift,
                            spread: 0.0,
                            color: rgba(0, 0, 0, 0.16 + 0.22 * lift),
                            inset: false,
                        })
                        .inert()
                })
                .key("nav-lens-shadow-host")
                .pin(Some(0.0), Some(0.0), None, None)
                .live_offset(&s.nav_lens_stage_off)
                .size(NAV_LENS_HOST_BOX, NAV_LENS_HOST_BOX),
        );
    }

    // Interim glass body while refraction lens inputs are not all ready: matches the resting
    // refractive body blend (`mix(mix(w, 1-dark, 0.25), rest_fill, rest_fill.a)` ≈ 59% black / 78% white
    // over blurred wallpaper) + Rune native backdrop blur, placed below `visuals`.
    if lens_pending && has_active_nav {
        let rest_fill = if dark { rgba(0, 0, 0, 0.59) } else { rgba(255, 255, 255, 0.78) };
        let blur_pt = s.glass_blur.max(2.0);
        stage = stage.child(
            el()
                .key("nav-lens-pending-glass")
                .instant_changes()
                .transition(rune::Transition::none())
                .pixel_snap(false)
                .pin(Some(0.0), Some(0.0), None, None)
                .live_offset(&s.nav_lens_pos)
                .size(p.lens_w, p.lens_h)
                .radius(p.lens_r)
                .continuous_corners()
                .fill(rest_fill)
                .backdrop_blur(BackdropBlur::new(blur_pt).saturate(1.25))
                .inert(),
        );
    } else if !lens_glass && !lens_pending && has_active_nav {
        // Non-glass selected/press background block (React `data-nav-lens` with plainStateBg):
        // one opaque block that springs between items and grows while pressed, no fade layer.
        stage = stage.child(
            el()
                .key("nav-lens-solid")
                .instant_changes()
                .transition(rune::Transition::none())
                .pixel_snap(false)
                .pin(Some(0.0), Some(0.0), None, None)
                .live_offset(&s.nav_lens_pos)
                .size(p.lens_w, p.lens_h)
                .radius(p.lens_r)
                .continuous_corners()
                .fill(plain_state_bg)
                .inert(),
        );
    }

    // 4) Nav visuals wrapper: transparent keyed subtree captured for the lens content-refraction
    // layer (`Tx::capture_subtree_with("nav-visuals")`). Items never scale or follow the pointer.
    let mut visuals = el()
        .key("nav-visuals")
        .pin(Some(0.0), Some(0.0), None, None)
        .size(sw_t, sh_t)
        .live_width(&s.nav_stage_w)
        .live_height(&s.nav_stage_h);
    for (i, item) in p.items.iter().copied().enumerate() {
        let [ix, iy] = p.item_positions.get(i).copied().unwrap_or_else(|| item_pos2(i, p.is_top));
        let use_accent = p.actives[i] && p.active_fill_visible;
        let item_hover = if !p.actives[i] && !p.hover_suppressed { Some(hover_fill) } else { None };
        let swap_incoming = p.swap_path == item.path;
        let swap_on = !p.swap_path.is_empty() && swap_incoming;
        let mut node = nav_item_el(
            item,
            p.actives[i],
            use_accent,
            glass_on,
            dark,
            icon_color,
            accent,
            p.show_label,
            crate::i18n::t(item.label_key),
            item_hover,
            if swap_on { p.swap_t } else { 1.0 },
            swap_incoming,
            swap_on,
        );
        node = node.key(format!("nav-item:{}", item.path)).pin(Some(ix), Some(iy), None, None);
        if let Some(live) = s.nav_item_offsets.get(i) {
            node = node.live_offset(live);
        }
        visuals = visuals.child(node);
    }
    stage = stage.child(visuals);

    // Non-glass lens-shaped tint: a clipped window at the lens rect redraws the nav content in
    // accent color, so only the part under the moving lens turns theme color, not the whole item.
    // Outer moves by nav_lens_pos and inner counter-moves by nav_lens_neg so icons stay at stage
    // coordinates on live-only frames without view rebuilds.
    if !lens_glass && !lens_pending && has_active_nav {
        let tint = el()
            .key("nav-lens-tint")
            .pin(Some(0.0), Some(0.0), None, None)
            .live_offset(&s.nav_lens_pos)
            .size(p.lens_w, p.lens_h)
            .radius(p.lens_r)
            .continuous_corners()
            .clip_rounded(p.lens_r)
            .fill(plain_state_bg)
            .pixel_snap(false)
            .transition(rune::Transition::none())
            .instant_changes()
            .inert();
        let mut tint_inner = el()
            .key("nav-lens-tint-inner")
            .pin(Some(0.0), Some(0.0), None, None)
            .live_offset(&s.nav_lens_neg)
            .size(sw_t, sh_t)
            .live_width(&s.nav_stage_w)
            .live_height(&s.nav_stage_h)
            .pixel_snap(false)
            .transition(rune::Transition::none())
            .instant_changes()
            .inert();
        for (i, item) in p.items.iter().copied().enumerate() {
            let [ix, iy] = p.item_positions.get(i).copied().unwrap_or_else(|| item_pos2(i, p.is_top));
            let swap_incoming = p.swap_path == item.path;
            let swap_on = !p.swap_path.is_empty() && swap_incoming;
            let mut node = nav_item_el(
                item,
                p.actives[i] && p.active_fill_visible,
                true,
                glass_on,
                dark,
                icon_color,
                accent,
                p.show_label,
                crate::i18n::t(item.label_key),
                None,
                if swap_on { p.swap_t } else { 1.0 },
                swap_incoming,
                swap_on,
            )
            .key(format!("nav-tint-item:{}", item.path))
            .pin(Some(ix), Some(iy), None, None);
            if let Some(live) = s.nav_item_offsets.get(i) {
                node = node.live_offset(live);
            }
            tint_inner = tint_inner.child(node);
        }
        stage = stage.child(tint.child(tint_inner));
    }

    // 5) WGSL refraction lens above nav visuals: inside the lens shape its opaque background
    // covers the plain icons and composites the refracted/fringed content texture on top. Works for
    // both cached wallpapers and live backdrops (video/solid/MR via the probe texture).
    if lens_glass && has_active_nav {
        stage = stage.child(nav_lens_slot_el(s));
    }

    // Outer floating pill container (`borderRadius="3xl"` = 48px, boxShadow none, py/px 8px).
    let mut pill = col()
        .key("main-sidebar")
        .w(sw_t + 16.0)
        .h(sh_t + 16.0)
        .live_width(&s.nav_pill_w)
        .live_height(&s.nav_pill_h)
        .padding(8.0)
        .radius(48.0)
        .continuous_corners()
        .child(stage)
        // Layout reflow (visibility/order changes) is interpolated in `poll` together with the
        // lens, so let Rune land each frame's computed geometry instead of double-springing it.
        .instant_changes();

    if glass_on {
        let glass_bg = if dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.25) };
        pill = pill
            .fill(glass_bg)
            .backdrop_blur(BackdropBlur::new(s.glass_blur.max(0.5)));
    } else {
        let solid_bg = if dark { hex(0x111111) } else { hex(0xFFFFFF) };
        let solid_border = if dark { rgba(51, 51, 51, 0.5) } else { rgba(200, 200, 200, 0.3) };
        pill = pill.fill(solid_bg).border(1.0, solid_border);
    }

    // Chakra `left: 6` resolves via the space scale (`space.6 = 1.5rem` = 24px). Flex centering
    // keeps the capsule centered during pure layout relayout (window drags) without re-running view.
    let mut wrap = col()
        .key("shell-sidebar")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full();
    wrap = wrap.child(pill);
    if p.is_top {
        wrap.items_center().pt(54.0)
    } else {
        wrap.justify_center().items_start().pl(24.0)
    }
}
