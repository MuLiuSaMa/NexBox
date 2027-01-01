//! 1:1 port of `src/components/GameLauncher.tsx` (quick-launch.json store, icons via get_file_icon,
//! launch via launch_game, add/remove/reorder/resize, dashed empty state, add-game modal).

use std::collections::{HashMap, HashSet};
use std::sync::{Mutex, OnceLock};
use std::time::Duration;

use nexbox_lib::host::AppContext;
use rune::{
    col, el, icon, row, text, Color, Cursor, Drag, Easing, El, LoopSpec, Phase, ScrollSpec, Spring, SurfaceFit, TextEdit, Tx,
};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::api;
use crate::i18n::t;
use crate::icons;
use crate::images::ImgCache;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_3XL, R_MD};
use crate::ui;
use crate::widgets::{liquid_glass_card, GlassCardOpts};

use super::{md_btn, modal_header, modal_shell, now_epoch_ms, spawn_async, spinner_el};

const STORE_KEY_GAMES: &str = "nexbox_game_launcher_games";
const STORE_KEY_ICONS: &str = "nexbox_game_launcher_icons";
const STORE_KEY_SIZE: &str = "nexbox_game_launcher_size";
const DRAFT_NAME_KEY: &str = "nexbox_game_launcher_draft_name";
const DRAFT_PATH_KEY: &str = "nexbox_game_launcher_draft_path";

const MIN_WIDTH: f32 = 180.0;
const MAX_WIDTH: f32 = 600.0;
const MIN_HEIGHT: f32 = 150.0;
const MAX_HEIGHT: f32 = 800.0;
const REORDER_SPRING: Spring = Spring::new(0.2, 0.0);

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct GameShortcut {
    pub id: String,
    pub name: String,
    pub path: String,
    #[serde(default, rename = "isDefault")]
    pub is_default: bool,
}

pub struct GlReorderDrag {
    pub active_id: String,
    pub start_idx: usize,
    pub cur_idx: usize,
    pub dy: f32,
    pub armed: bool,
    pub orig_ids: Vec<String>,
    pub slot_tops: Vec<f32>,
}

pub struct GlState {
    pub loaded: bool,
    pub is_loading: bool,
    pub games: Vec<GameShortcut>,
    pub icons: HashMap<String, String>,
    pub icon_loading: HashSet<String>,
    pub icon_failed: HashSet<String>,
    pub launching_id: Option<String>,
    pub dragging_id: Option<String>,
    pub gl_drag: Option<GlReorderDrag>,
    pub row_rects: HashMap<String, [f32; 4]>,
    pub settle_offsets: Option<HashMap<String, [f32; 2]>>,
    pub settle_clear_at: f64,
    pub marquee_text_w: HashMap<String, f32>,
    pub add_modal_open: bool,
    pub name_edit: TextEdit,
    pub path_edit: TextEdit,
    pub draft_name_saved: String,
    pub draft_path_saved: String,
    pub last_draft_save: f64,
    pub card_w: f32,
    pub card_h: f32,
}

impl Default for GlState {
    fn default() -> Self {
        Self {
            loaded: false,
            is_loading: true,
            games: Vec::new(),
            icons: HashMap::new(),
            icon_loading: HashSet::new(),
            icon_failed: HashSet::new(),
            launching_id: None,
            dragging_id: None,
            gl_drag: None,
            row_rects: HashMap::new(),
            settle_offsets: None,
            settle_clear_at: 0.0,
            marquee_text_w: HashMap::new(),
            add_modal_open: false,
            name_edit: TextEdit::default(),
            path_edit: TextEdit::default(),
            draft_name_saved: String::new(),
            draft_path_saved: String::new(),
            last_draft_save: 0.0,
            card_w: 220.0,
            card_h: MIN_HEIGHT,
        }
    }
}

enum GlMsg {
    Icon { id: String, uri: Option<String> },
    Launched { id: String },
    ExePicked(Option<String>),
}

fn msg_queue() -> &'static Mutex<Vec<GlMsg>> {
    static Q: OnceLock<Mutex<Vec<GlMsg>>> = OnceLock::new();
    Q.get_or_init(|| Mutex::new(Vec::new()))
}

fn push_msg(m: GlMsg) {
    if let Ok(mut q) = msg_queue().lock() {
        q.push(m);
    }
    super::wake_and_redraw();
}

// ---- quick-launch.json helpers ----

fn ql_get(ctx: &AppContext, key: &str) -> Option<Value> {
    ctx.store("quick-launch.json").ok()?.get(key)
}

fn ql_set(ctx: &AppContext, key: &str, val: Value) {
    if let Ok(st) = ctx.store("quick-launch.json") {
        st.set(key.to_string(), val);
        let _ = st.save();
    }
}

fn ql_del(ctx: &AppContext, key: &str) {
    if let Ok(st) = ctx.store("quick-launch.json") {
        st.delete(key);
        let _ = st.save();
    }
}

fn save_user_games(ctx: &AppContext, games: &[GameShortcut]) {
    let user: Vec<GameShortcut> = games.iter().filter(|g| !g.is_default).cloned().collect();
    if let Ok(v) = serde_json::to_value(&user) {
        ql_set(ctx, STORE_KEY_GAMES, v);
    }
}

fn parse_size(v: &Value) -> Option<(f32, f32)> {
    let w = v.get("width").and_then(|x| x.as_f64())? as f32;
    let h = v.get("height").and_then(|x| x.as_f64())? as f32;
    if w.is_finite() && h.is_finite() {
        Some((
            w.clamp(MIN_WIDTH, MAX_WIDTH),
            h.clamp(MIN_HEIGHT, MAX_HEIGHT),
        ))
    } else {
        None
    }
}

fn load_initial(ctx: &AppContext, gl: &mut GlState) {
    gl.is_loading = true;

    // Games: quick-launch.json first, migrate from settings.json if empty.
    let mut game_list: Vec<GameShortcut> = ql_get(ctx, STORE_KEY_GAMES)
        .and_then(|v| serde_json::from_value::<Vec<GameShortcut>>(v).ok())
        .unwrap_or_default();
    if game_list.is_empty() {
        if let Some(legacy) = api::read_setting::<Vec<GameShortcut>>(STORE_KEY_GAMES) {
            if !legacy.is_empty() {
                game_list = legacy;
                save_user_games(ctx, &game_list);
            }
        }
    }

    // Icons map: quick-launch.json first, migrate from settings.json if null.
    let mut saved_icons: Option<HashMap<String, String>> = ql_get(ctx, STORE_KEY_ICONS)
        .and_then(|v| serde_json::from_value::<HashMap<String, String>>(v).ok());
    if saved_icons.is_none() {
        if let Some(legacy) = api::read_setting::<HashMap<String, String>>(STORE_KEY_ICONS) {
            if let Ok(v) = serde_json::to_value(&legacy) {
                ql_set(ctx, STORE_KEY_ICONS, v);
            }
            saved_icons = Some(legacy);
        }
    }
    if let Some(map) = saved_icons {
        gl.icons = map;
    }

    // Card size.
    let size_v = ql_get(ctx, STORE_KEY_SIZE).or_else(|| api::read_setting::<Value>(STORE_KEY_SIZE));
    if let Some(sv) = size_v {
        if let Some((w, h)) = parse_size(&sv) {
            gl.card_w = w;
            gl.card_h = h;
            ql_set(ctx, STORE_KEY_SIZE, json!({ "width": w, "height": h }));
        }
    }

    // Drafts.
    let dn = ql_get(ctx, DRAFT_NAME_KEY)
        .and_then(|v| v.as_str().map(|s| s.to_string()))
        .unwrap_or_default();
    let dp = ql_get(ctx, DRAFT_PATH_KEY)
        .and_then(|v| v.as_str().map(|s| s.to_string()))
        .unwrap_or_default();
    gl.name_edit = TextEdit::new(&dn);
    gl.path_edit = TextEdit::new(&dp);
    gl.draft_name_saved = dn;
    gl.draft_path_saved = dp;

    gl.games = game_list;
    gl.loaded = true;
    gl.is_loading = false;
}

fn spawn_fetch_icon(id: String, path: String) {
    spawn_async(async move {
        let res = api::call("get_file_icon", json!({ "filePath": path })).await;
        let uri = res.ok().and_then(|v| v.as_str().map(|s| s.to_string()));
        push_msg(GlMsg::Icon { id, uri });
    });
}

fn spawn_launch(id: String, path: String) {
    spawn_async(async move {
        let _ = api::call("launch_game", json!({ "gamePath": path })).await;
        push_msg(GlMsg::Launched { id });
    });
}

fn fn_name_edit(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.home.gl.name_edit
}

fn fn_path_edit(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.home.gl.path_edit
}

pub fn needs_anim_frame(_s: &AppState) -> bool {
    // 游戏列表/图标加载与启动中的转圈均为渲染器 LoopSpec 自转动画；所有状态变更经 push_msg ->
    // wake_and_redraw 即时推送。拖拽归位弹簧在 poll 内自行 tx.wake_after(8ms) 与 tx.animated()。
    false
}

fn estimate_text_width(s: &str) -> f32 {
    let mut w = 0.0f32;
    for ch in s.chars() {
        if (ch as u32) >= 0x2E80 {
            w += 14.0;
        } else {
            w += 7.4;
        }
    }
    w
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;

    if s.pages.home.gl.settle_offsets.is_some() {
        if now >= s.pages.home.gl.settle_clear_at {
            s.pages.home.gl.settle_offsets = None;
            s.pages.home.gl.settle_clear_at = 0.0;
            // offset 弹簧必须在非输入 turn 显式 tx.animated()，否则 motion_needs_cause 会直接瞬移。
            tx.animated();
            changed = true;
        } else {
            tx.wake_after(Duration::from_millis(8));
        }
    }

    if !s.pages.home.gl.loaded {
        load_initial(&s.ctx, &mut s.pages.home.gl);
        changed = true;
    }

    let msgs: Vec<GlMsg> = match msg_queue().lock() {
        Ok(mut q) if !q.is_empty() => std::mem::take(&mut *q),
        _ => Vec::new(),
    };
    for m in msgs {
        changed = true;
        match m {
            GlMsg::Icon { id, uri } => {
                s.pages.home.gl.icon_loading.remove(&id);
                match uri {
                    Some(u) => {
                        s.pages.home.gl.icons.insert(id, u);
                        let icons_map = s.pages.home.gl.icons.clone();
                        if let Ok(v) = serde_json::to_value(&icons_map) {
                            ql_set(&s.ctx, STORE_KEY_ICONS, v);
                        }
                    }
                    None => {
                        s.pages.home.gl.icon_failed.insert(id);
                    }
                }
            }
            GlMsg::Launched { id } => {
                if s.pages.home.gl.launching_id.as_deref() == Some(id.as_str()) {
                    s.pages.home.gl.launching_id = None;
                }
            }
            GlMsg::ExePicked(picked) => {
                if let Some(path) = picked {
                    s.pages.home.gl.path_edit = TextEdit::new(&path);
                    if s.pages.home.gl.name_edit.text.trim().is_empty() {
                        let fname = path
                            .rsplit(|c| c == '/' || c == '\\')
                            .next()
                            .unwrap_or("")
                            .to_string();
                        let lower = fname.to_lowercase();
                        let clean = if lower.ends_with(".exe") || lower.ends_with(".lnk") {
                            fname[..fname.len() - 4].to_string()
                        } else {
                            fname
                        };
                        s.pages.home.gl.name_edit = TextEdit::new(&clean);
                    }
                }
            }
        }
    }

    // Extract icons for games missing cached icons (`useEffect([games])` equivalent).
    let to_fetch: Vec<(String, String)> = {
        let gl = &mut s.pages.home.gl;
        let mut out = Vec::new();
        for g in &gl.games {
            if !gl.icons.contains_key(&g.id)
                && !gl.icon_loading.contains(&g.id)
                && !gl.icon_failed.contains(&g.id)
            {
                out.push((g.id.clone(), g.path.clone()));
            }
        }
        for (id, _) in &out {
            gl.icon_loading.insert(id.clone());
        }
        out
    };
    for (id, path) in to_fetch {
        spawn_fetch_icon(id, path);
    }

    // Persist draft text when changed (debounced ~0.8s).
    {
        let gl = &s.pages.home.gl;
        let dirty =
            gl.name_edit.text != gl.draft_name_saved || gl.path_edit.text != gl.draft_path_saved;
        if dirty && now - gl.last_draft_save >= 0.8 {
            let dn = gl.name_edit.text.clone();
            let dp = gl.path_edit.text.clone();
            ql_set(&s.ctx, DRAFT_NAME_KEY, Value::String(dn.clone()));
            ql_set(&s.ctx, DRAFT_PATH_KEY, Value::String(dp.clone()));
            let gl_mut = &mut s.pages.home.gl;
            gl_mut.draft_name_saved = dn;
            gl_mut.draft_path_saved = dp;
            gl_mut.last_draft_save = now;
        }
    }

    // 拖动排序期间不再强制每次 poll 都提交：换位由拖动处理器自己提交，其余移动事件是
    // live_only 的（否则每个指针事件都整棵树重建）。
    changed
}

// 无平坦段的余弦往返曲线 y(t) = 0.5 - 0.5*cos(2πt)（33 点采样，相邻 y 差 >= 0.0096）：
// 相邻 y 严格不等 => piecewise_flat_end 恒 None => 不进 dwell 定时器休眠，schedule_loop_wake 走
// mark_loops_active(true) => rt.animating 恒 true，由引擎合成器时钟按显示器刷新率自驱动逐帧推进。
// 首尾 y=0 且导数为 0：两端自然减速停稳再往回滚，周期 wrap 处零跳变。
const MARQUEE_PINGPONG: &[[f32; 2]] = &[
    [0.0, 0.0], [0.03125, 0.009607], [0.0625, 0.03806], [0.09375, 0.084265],
    [0.125, 0.146447], [0.15625, 0.222215], [0.1875, 0.308658], [0.21875, 0.402455],
    [0.25, 0.5], [0.28125, 0.597545], [0.3125, 0.691342], [0.34375, 0.777785],
    [0.375, 0.853553], [0.40625, 0.915735], [0.4375, 0.96194], [0.46875, 0.990393],
    [0.5, 1.0], [0.53125, 0.990393], [0.5625, 0.96194], [0.59375, 0.915735],
    [0.625, 0.853553], [0.65625, 0.777785], [0.6875, 0.691342], [0.71875, 0.597545],
    [0.75, 0.5], [0.78125, 0.402455], [0.8125, 0.308658], [0.84375, 0.222215],
    [0.875, 0.146447], [0.90625, 0.084265], [0.9375, 0.03806], [0.96875, 0.009607],
    [1.0, 0.0],
];

fn marquee_view(game_id: &str, name: &str, color: Color, avail_w: f32, text_w: f32) -> El {
    let avail_w = avail_w.max(1.0);
    let text_w = if text_w.is_finite() && text_w > 0.0 {
        text_w
    } else {
        estimate_text_width(name)
    };
    let overflow = (text_w - avail_w).max(0.0);

    // 视口用 .clip_x() 横向裁剪；文字本体挂原生 LoopSpec（x 相对文字自身宽度 nw 的比例）。
    // .pixel_snap(false) 让 marquee_fits 拒绝整像素 SlideKind::Marquee 记录并关闭子树文字整像素 snap，
    // 配合 .pixel_snap_offset(false) 跳过 prop::OFFSET 的 offset_delta_px 取整 —— 普通帧按精确浮点
    // 亚像素绘制文字（慢速滚动不再一像素一格跳），纯 prop::OFFSET 步进不 dirty state 不重建 view。
    let gid_txt = game_id.to_string();
    let mut label = text(name.to_string())
        .font(ts(14.0, 500.0))
        .color(color)
        .shrink_by(0.0)
        .on_layout_tx(move |s: &mut AppState, rect: [f32; 4], tx: &mut Tx| {
            let prev = s.pages.home.gl.marquee_text_w.get(&gid_txt).copied().unwrap_or(0.0);
            if rect[2].is_finite() && rect[2] > 0.0 && (prev - rect[2]).abs() > 0.5 {
                s.pages.home.gl.marquee_text_w.insert(gid_txt.clone(), rect[2]);
                tx.animated();
            } else {
                tx.live_only();
            }
        });

    if overflow > 2.0 {
        let ratio = (overflow / text_w).clamp(0.0, 1.0);
        label = label
            .nowrap()
            .looping(LoopSpec::slide(12.0, [0.0, 0.0], [-ratio, 0.0]).easing(Easing::Piecewise(MARQUEE_PINGPONG)).fps(60.0))
            .pixel_snap(false)
            .pixel_snap_offset(false);
    } else {
        label = label.truncate();
    }

    row()
        .grow(1.0)
        .min_w(0.0)
        .h(20.0)
        .items_center()
        .clip_x()
        .child(label)
}

fn game_icon_view(
    icon_uri: Option<&String>,
    fallback_bg: Color,
    desc_color: Color,
    _s: &AppState,
) -> El {
    if let Some(uri) = icon_uri {
        let px = ImgCache::global().and_then(|c| c.resolve(uri, 24.0));
        if let Some(px) = px {
            return el()
                .size(20.0, 20.0)
                .radius(4.0)
                .pixels_fit(&px, SurfaceFit::Fill)
                .clip_rounded(4.0);
        }
    }
    el().size(20.0, 20.0)
        .radius(4.0).continuous_corners()
        .fill(fallback_bg)
        .center()
        .child(icon(&icons::FileBox, 14.0).color(desc_color))
}

fn on_resize_drag(edge: u8, s: &mut AppState, d: &mut Drag) {
    match d.phase {
        Phase::Down => {
            d.data_rect[0] = s.pages.home.gl.card_w;
            d.data_rect[1] = s.pages.home.gl.card_h;
        }
        Phase::Move => {
            let mut w = d.data_rect[0];
            let mut h = d.data_rect[1];
            if edge == 0 || edge == 2 {
                w = (d.data_rect[0] - d.dx).clamp(MIN_WIDTH, MAX_WIDTH);
            }
            if edge == 1 || edge == 2 {
                h = (d.data_rect[1] - d.dy).clamp(MIN_HEIGHT, MAX_HEIGHT);
            }
            let gl = &mut s.pages.home.gl;
            let nw = w.round();
            let nh = h.round();
            if (gl.card_w - nw).abs() > 0.1 || (gl.card_h - nh).abs() > 0.1 {
                gl.card_w = nw;
                gl.card_h = nh;
                ql_set(&s.ctx, STORE_KEY_SIZE, json!({ "width": nw, "height": nh }));
            }
        }
        _ => {}
    }
}

fn moved_index(orig_idx: usize, from: usize, to: usize) -> usize {
    if from < to && orig_idx > from && orig_idx <= to {
        orig_idx - 1
    } else if from > to && orig_idx >= to && orig_idx < from {
        orig_idx + 1
    } else {
        orig_idx
    }
}

/// (ox, oy, instant) on the keyed outer slot wrapper: layout stays frozen during Move so only
/// `prop::OFFSET` tracks animate (`tx.animated()` required for non-input turns).
fn gl_item_offset(gl: &GlState, id: &str) -> (f32, f32, bool) {
    if let Some(map) = &gl.settle_offsets {
        let off = map.get(id).copied().unwrap_or([0.0, 0.0]);
        return (off[0], off[1], true);
    }
    if let Some(d) = gl.gl_drag.as_ref() {
        if d.armed {
            if let Some(orig_idx) = d.orig_ids.iter().position(|x| x == id) {
                if id == d.active_id {
                    return (0.0, d.dy, true);
                }
                let new_idx = moved_index(orig_idx, d.start_idx, d.cur_idx);
                let new_top = d.slot_tops.get(new_idx).copied().unwrap_or(new_idx as f32 * 48.0);
                let old_top = d.slot_tops.get(orig_idx).copied().unwrap_or(orig_idx as f32 * 48.0);
                return (0.0, new_top - old_top, false);
            }
        }
    }
    (0.0, 0.0, false)
}

fn on_reorder_drag(game_id: String, s: &mut AppState, d: &mut Drag, tx: &mut Tx) {
    match d.phase {
        Phase::Down => {
            let gl = &mut s.pages.home.gl;
            let user_ids: Vec<String> = gl
                .games
                .iter()
                .filter(|g| !g.is_default)
                .map(|g| g.id.clone())
                .collect();
            let start_idx = user_ids.iter().position(|id| id == &game_id).unwrap_or(0);
            let slot_tops: Vec<f32> = user_ids
                .iter()
                .enumerate()
                .map(|(i, id)| gl.row_rects.get(id).map(|r| r[1]).unwrap_or(i as f32 * 48.0))
                .collect();
            gl.settle_offsets = None;
            gl.settle_clear_at = 0.0;
            gl.gl_drag = Some(GlReorderDrag {
                active_id: game_id.clone(),
                start_idx,
                cur_idx: start_idx,
                dy: 0.0,
                armed: false,
                orig_ids: user_ids,
                slot_tops,
            });
            gl.dragging_id = Some(game_id);
        }
        Phase::Move => {
            let gl = &mut s.pages.home.gl;
            let Some(mut st) = gl.gl_drag.take() else {
                tx.live_only();
                return;
            };
            if d.cancelled || d.escaped {
                gl.dragging_id = None;
                // 布局顺序从未改动，清 offset 后由弹簧弹回原槽位。
                tx.animated();
                return;
            }
            let prev = (st.armed, st.cur_idx, st.dy.to_bits());
            if !st.armed && d.dx * d.dx + d.dy * d.dy >= 16.0 {
                st.armed = true;
            }
            if st.armed {
                st.dy = d.dy;
                let n = st.orig_ids.len();
                if n > 1 {
                    let last = st.slot_tops.len() - 1;
                    let measured = (st.slot_tops[last] - st.slot_tops[0]).abs() / last as f32;
                    let stride = if measured.is_finite() && measured > 4.0 { measured } else { 48.0 };
                    st.cur_idx = ((st.start_idx as f32 + d.dy / stride).round().max(0.0) as usize).min(n - 1);
                }
            }
            let next = (st.armed, st.cur_idx, st.dy.to_bits());
            gl.gl_drag = Some(st);
            if next != prev {
                // motion_needs_cause 下拖动 Move 必须显式 animated，否则整批 commit 落地瞬移。
                tx.animated();
            } else {
                tx.live_only();
            }
        }
        Phase::Up => {
            let gl = &mut s.pages.home.gl;
            gl.dragging_id = None;
            let Some(st) = gl.gl_drag.take() else {
                tx.live_only();
                return;
            };
            if st.armed && !d.cancelled && !d.escaped && st.cur_idx != st.start_idx {
                let mut user_games: Vec<GameShortcut> = gl.games.iter().filter(|g| !g.is_default).cloned().collect();
                let defaults: Vec<GameShortcut> = gl.games.iter().filter(|g| g.is_default).cloned().collect();
                if st.start_idx < user_games.len() {
                    let item = user_games.remove(st.start_idx);
                    let to = st.cur_idx.min(user_games.len());
                    user_games.insert(to, item);
                    let next_user_ids: Vec<String> = user_games.iter().map(|g| g.id.clone()).collect();
                    let mut merged = user_games;
                    merged.extend(defaults);
                    gl.games = merged;
                    save_user_games(&s.ctx, &gl.games);

                    // 两帧 FLIP：第 1 帧 INSTANT 落回拖动前的视觉位置，第 2 帧清 map 弹到 (0,0)。
                    let mut map = HashMap::new();
                    for (new_pos, id) in next_user_ids.iter().enumerate() {
                        if let Some(orig_idx) = st.orig_ids.iter().position(|x| x == id) {
                            let old_top = st.slot_tops.get(orig_idx).copied().unwrap_or(orig_idx as f32 * 48.0);
                            let new_top = st.slot_tops.get(new_pos).copied().unwrap_or(new_pos as f32 * 48.0);
                            let cur_visual_y = if id == &st.active_id {
                                st.slot_tops.get(st.start_idx).copied().unwrap_or(old_top) + st.dy
                            } else {
                                let m_idx = moved_index(orig_idx, st.start_idx, st.cur_idx);
                                st.slot_tops.get(m_idx).copied().unwrap_or(new_top)
                            };
                            let oy = cur_visual_y - new_top;
                            if oy.abs() > 0.01 {
                                map.insert(id.clone(), [0.0, oy]);
                            }
                        }
                    }
                    gl.settle_offsets = Some(map);
                    gl.settle_clear_at = tx.clock() + 0.02;
                }
            }
            tx.animated();
            tx.wake_after(Duration::from_millis(8));
        }
    }
}

pub fn game_launcher_view(s: &AppState) -> El {
    let pal = s.pal();
    let gl = &s.pages.home.gl;
    let title_color = if pal.dark {
        hex(0xFFFFFF)
    } else {
        hex(0x1A202C)
    };
    let desc_color = if pal.dark {
        hex(0xFFFFFF)
    } else {
        hex(0x718096)
    };
    let header_color = title_color;
    let card_bg = if pal.dark {
        hex(0x222222)
    } else {
        hex(0xEDF2F7)
    };
    let hover_bg = if pal.dark {
        hex(0x2A2A2A)
    } else {
        hex(0xE2E8F0)
    };
    let icon_fallback_bg = if s.glass_on {
        if pal.dark {
            rgba(255, 255, 255, 0.10)
        } else {
            rgba(0, 0, 0, 0.06)
        }
    } else {
        card_bg
    };
    let handle_hover_bg = if pal.dark {
        rgba(255, 255, 255, 0.12)
    } else {
        rgba(0, 0, 0, 0.12)
    };
    let corner_color = if pal.dark {
        rgba(255, 255, 255, 0.25)
    } else {
        rgba(0, 0, 0, 0.25)
    };

    let header = row()
        .w_full()
        .justify_between()
        .items_center()
        .mb(12.0)
        .child(
            row()
                .gap(8.0)
                .items_center()
                .child(icon(&icons::Gamepad2, 16.0).color(header_color))
                .child(
                    text(t("gameLauncher.title"))
                        .font(ts(14.0, 600.0))
                        .color(header_color),
                ),
        )
        .child(
            row()
                .size(24.0, 24.0)
                .radius(999.0)
                .center()
                .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
                .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
                .on_press(|s: &mut AppState, _tx: &mut Tx| {
                    s.pages.home.gl.add_modal_open = true;
                })
                .child(icon(&icons::Plus, 16.0).color(header_color)),
        );

    let avail_w = (gl.card_w - 114.0).max(40.0);
    let body_content: El = if gl.is_loading {
        row()
            .w_full()
            .justify_center()
            .py(16.0)
            .child(spinner_el(s, 16.0, desc_color))
    } else if gl.games.is_empty() {
        let dashed_inner = col()
            .w_full()
            .padding(12.0)
            .items_center()
            .on_press(|s: &mut AppState, _tx: &mut Tx| {
                s.pages.home.gl.add_modal_open = true;
            })
            .child(icon(&icons::Plus, 20.0).color(desc_color).mb(4.0))
            .child(
                text(t("gameLauncher.addGame"))
                    .font(ts(12.0, 400.0))
                    .color(desc_color),
            );
        liquid_glass_card(dashed_inner, s, GlassCardOpts::default().dashed(true))
    } else {
        let mut list_col = col().w_full().gap(8.0).items_stretch();
        let row_glass_bg = if pal.dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.25) };
        let row_glass_hover = if pal.dark { rgba(255, 255, 255, 0.08) } else { rgba(255, 255, 255, 0.5) };
        let row_glass_glow = if pal.dark { rgba(255, 255, 255, 0.45) } else { rgba(255, 255, 255, 0.8) };
        // User games first, then default games (GameLauncher.tsx lines 689-742).
        for game in gl.games.iter().filter(|g| !g.is_default) {
            let gid = game.id.clone();
            let gpath = game.path.clone();
            let gid_for_drag = game.id.clone();
            let gid_for_remove = game.id.clone();
            let launching = gl.launching_id.as_deref() == Some(game.id.as_str());
            let dragging = gl.dragging_id.as_deref() == Some(game.id.as_str());

            let grip = el()
                .size(18.0, 18.0)
                .center()
                .child(icon(&icons::GripVertical, 14.0).color(desc_color))
                .on_press(|_s: &mut AppState, _tx: &mut Tx| {})
                .on_drag(move |s: &mut AppState, d: &mut Drag, tx: &mut Tx| {
                    on_reorder_drag(gid_for_drag.clone(), s, d, tx);
                });

            let mut item_row = row()
                .w_full()
                .gap(4.0)
                .padding(8.0)
                .radius(R_MD)
                .continuous_corners()
                .items_center()
                .hover_group()
                .opacity(if dragging { 0.85 } else { 1.0 })
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    if s.pages.home.gl.launching_id.is_some() {
                        return;
                    }
                    s.pages.home.gl.launching_id = Some(gid.clone());
                    spawn_launch(gid.clone(), gpath.clone());
                })
                .child(grip)
                .child(game_icon_view(
                    gl.icons.get(&game.id),
                    icon_fallback_bg,
                    desc_color,
                    s,
                ))
                .child(marquee_view(
                    &game.id,
                    &game.name,
                    title_color,
                    avail_w,
                    gl.marquee_text_w.get(&game.id).copied().unwrap_or(0.0),
                ));

            if launching {
                item_row = item_row.child(spinner_el(s, 12.0, desc_color));
            } else {
                item_row = item_row.child(
                    row()
                        .size(24.0, 24.0)
                        .radius(999.0)
                        .center()
                        .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
                        .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
                        .group_opacity(0.0, 1.0)
                        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                            let gl = &mut s.pages.home.gl;
                            gl.games.retain(|g| g.id != gid_for_remove);
                            save_user_games(&s.ctx, &gl.games);
                        })
                        .child(icon(&icons::X, 12.0).color(title_color)),
                );
            }

            if s.glass_on {
                item_row = item_row
                    .fill(row_glass_bg)
                    .hover_fill(row_glass_hover)
                    .border(0.0, Color::TRANSPARENT)
                    .backdrop_blur(rune::BackdropBlur::new(s.glass_blur.max(1.0)).saturate(1.3))
                    .child(crate::glass::glow_border_overlay(R_MD, row_glass_glow, 1.5).inert());
            } else {
                item_row = item_row.fill(card_bg).hover_fill(hover_bg);
            }

            let (ox, oy, instant) = gl_item_offset(gl, &game.id);
            let lifted = instant
                && gl.settle_offsets.is_none()
                && gl.gl_drag.as_ref().map(|d| d.armed && d.active_id == game.id).unwrap_or(false);
            let lay_id = game.id.clone();
            let mut slot = col()
                .key(format!("gl-slot-{}", game.id))
                .w_full()
                .frame_motion(rune::Anim::INSTANT)
                .offset(ox, oy)
                .offset_motion(if instant { rune::Anim::INSTANT } else { rune::Anim::from(REORDER_SPRING) })
                .on_layout_tx(move |s: &mut AppState, rect: [f32; 4], tx: &mut Tx| {
                    let st = &mut s.pages.home.gl;
                    if st.gl_drag.is_none() && st.settle_offsets.is_none() {
                        st.row_rects.insert(lay_id.clone(), rect);
                    }
                    tx.live_only();
                })
                .child(item_row);
            if lifted {
                slot = slot.raise();
            }
            list_col = list_col.child(slot);
        }

        for game in gl.games.iter().filter(|g| g.is_default) {
            let gid = game.id.clone();
            let gpath = game.path.clone();
            let launching = gl.launching_id.as_deref() == Some(game.id.as_str());
            let mut item_row = row()
                .w_full()
                .gap(8.0)
                .padding(8.0)
                .radius(R_MD)
                .continuous_corners()
                .items_center()
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    if s.pages.home.gl.launching_id.is_some() {
                        return;
                    }
                    s.pages.home.gl.launching_id = Some(gid.clone());
                    spawn_launch(gid.clone(), gpath.clone());
                })
                .child(game_icon_view(
                    gl.icons.get(&game.id),
                    icon_fallback_bg,
                    desc_color,
                    s,
                ))
                .child(marquee_view(
                    &game.id,
                    &game.name,
                    title_color,
                    avail_w,
                    gl.marquee_text_w.get(&game.id).copied().unwrap_or(0.0),
                ));
            if launching {
                item_row = item_row.child(spinner_el(s, 12.0, desc_color));
            }
            if s.glass_on {
                item_row = item_row
                    .fill(row_glass_bg)
                    .hover_fill(row_glass_hover)
                    .border(0.0, Color::TRANSPARENT)
                    .backdrop_blur(rune::BackdropBlur::new(s.glass_blur.max(1.0)).saturate(1.3))
                    .child(crate::glass::glow_border_overlay(R_MD, row_glass_glow, 1.5).inert());
            } else {
                item_row = item_row.fill(card_bg).hover_fill(hover_bg);
            }

            let lay_id = game.id.clone();
            let slot = col()
                .key(format!("gl-slot-{}", game.id))
                .w_full()
                .frame_motion(rune::Anim::INSTANT)
                .offset(0.0, 0.0)
                .offset_motion(REORDER_SPRING)
                .on_layout_tx(move |s: &mut AppState, rect: [f32; 4], tx: &mut Tx| {
                    let st = &mut s.pages.home.gl;
                    if st.gl_drag.is_none() && st.settle_offsets.is_none() {
                        st.row_rects.insert(lay_id.clone(), rect);
                    }
                    tx.live_only();
                })
                .child(item_row);
            list_col = list_col.child(slot);
        }

        list_col
    };

    let is_empty_state = !gl.is_loading && gl.games.is_empty();
    let card_inner = if is_empty_state {
        col()
            .w(gl.card_w)
            .padding(12.0)
            .child(header)
            .child(body_content)
    } else {
        col()
            .w(gl.card_w)
            .h(gl.card_h)
            .padding(12.0)
            .child(header)
            .child(
                col()
                    .w_full()
                    .grow(1.0)
                    .min_h(0.0)
                    .scroll(ScrollSpec {
                        stick_bottom: false,
                    })
                    .child(body_content),
            )
    };
    let mut card = liquid_glass_card(card_inner, s, GlassCardOpts::default().radius(R_3XL))
        .clip_rounded(R_3XL);

    // Resize handles (left, top, corner), pinned inside card.
    let left_handle = el()
        .pin(Some(0.0), Some(0.0), None, Some(0.0))
        .w(5.0)
        .fill(Color::TRANSPARENT)
        .hover_fill(handle_hover_bg)
        .cursor(Cursor::ResizeColumn)
        .on_drag(|s: &mut AppState, d: &mut Drag, _tx: &mut Tx| on_resize_drag(0, s, d));

    let top_handle = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), None)
        .h(5.0)
        .fill(Color::TRANSPARENT)
        .hover_fill(handle_hover_bg)
        .cursor(Cursor::ResizeRow)
        .on_drag(|s: &mut AppState, d: &mut Drag, _tx: &mut Tx| on_resize_drag(1, s, d));

    let corner_handle = el()
        .pin(Some(0.0), Some(0.0), None, None)
        .size(14.0, 14.0)
        .cursor(Cursor::ResizeNwse)
        .on_drag(|s: &mut AppState, d: &mut Drag, _tx: &mut Tx| on_resize_drag(2, s, d))
        .child(
            el().pin(Some(2.0), Some(2.0), None, None)
                .size(8.0, 8.0)
                .border_sides([2.0, 0.0, 0.0, 2.0], corner_color)
                .inert(),
        );

    card = card
        .child(left_handle)
        .child(top_handle)
        .child(corner_handle);
    card
}

pub fn add_game_modal_overlay(s: &AppState) -> Option<El> {
    let gl = &s.pages.home.gl;
    if !gl.add_modal_open {
        return None;
    }
    let pal = s.pal();
    let title_color = if pal.dark {
        hex(0xFFFFFF)
    } else {
        hex(0x1A202C)
    };
    let desc_color = if pal.dark {
        hex(0xFFFFFF)
    } else {
        hex(0x718096)
    };
    let modal_bg = if pal.dark {
        hex(0x111111)
    } else {
        hex(0xFFFFFF)
    };

    let name_block = col()
        .w_full()
        .items_start()
        .child(
            text(t("gameLauncher.gameName"))
                .font(ts(14.0, 400.0))
                .color(desc_color)
                .mb(8.0),
        )
        .child(ui::input(
            "home-gl-add-name",
            &gl.name_edit,
            &t("gameLauncher.gameNamePlaceholder"),
            s,
            fn_name_edit,
        ));

    let folder_btn = row()
        .size(40.0, 40.0)
        .radius(12.0)
        .continuous_corners()
        .center()
        .fill(if s.glass_on { pal.input_bg } else { pal.solid_btn_bg() })
        .border(1.0, pal.border_strong)
        .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
        .on_press(|_s: &mut AppState, _tx: &mut Tx| {
            spawn_async(async {
                if let Ok(v) = api::call("select_exe_file", json!({})).await {
                    push_msg(GlMsg::ExePicked(v.as_str().map(|s| s.to_string())));
                }
            });
        })
        .child(icon(&icons::FolderOpen, 16.0).color(title_color));

    let path_input_row = row()
        .w_full()
        .gap(8.0)
        .items_center()
        .child(col().grow(1.0).min_w(0.0).child(ui::input(
            "home-gl-add-path",
            &gl.path_edit,
            &t("gameLauncher.gamePathPlaceholder"),
            s,
            fn_path_edit,
        )))
        .child(folder_btn);

    let path_block = col()
        .w_full()
        .items_start()
        .child(
            text(t("gameLauncher.gamePath"))
                .font(ts(14.0, 400.0))
                .color(desc_color)
                .mb(8.0),
        )
        .child(path_input_row);

    let body = col()
        .w_full()
        .gap(16.0)
        .items_stretch()
        .child(name_block)
        .child(path_block);

    let has_draft = !gl.name_edit.text.is_empty() || !gl.path_edit.text.is_empty();
    let can_add = !gl.name_edit.text.trim().is_empty() && !gl.path_edit.text.trim().is_empty();

    let mut footer = row().items_center().justify_end().gap(12.0);
    let ghost_bg = if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() };
    if has_draft {
        footer = footer.child(md_btn(
            &t("gameLauncher.clearContent"),
            None,
            pal.red,
            ghost_bg,
            if s.glass_on { pal.red_bg } else { pal.solidify_btn_hover(ghost_bg, pal.red_bg) },
            false,
            |s: &mut AppState, _tx: &mut Tx| {
                let gl = &mut s.pages.home.gl;
                gl.name_edit.clear();
                gl.path_edit.clear();
                ql_del(&s.ctx, DRAFT_NAME_KEY);
                ql_del(&s.ctx, DRAFT_PATH_KEY);
                gl.draft_name_saved.clear();
                gl.draft_path_saved.clear();
            },
        ));
    }
    footer = footer.child(md_btn(
        &t("common.cancel"),
        None,
        pal.text,
        ghost_bg,
        if s.glass_on { pal.hover } else { pal.solid_btn_hover() },
        false,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.home.gl.add_modal_open = false;
        },
    ));
    footer = footer.child(md_btn(
        &t("common.add"),
        None,
        pal.accent_fg,
        pal.accent,
        pal.accent_hover,
        !can_add,
        |s: &mut AppState, _tx: &mut Tx| {
            let gl = &mut s.pages.home.gl;
            let name = gl.name_edit.text.trim().to_string();
            let path = gl.path_edit.text.trim().to_string();
            if name.is_empty() || path.is_empty() {
                return;
            }
            let ng = GameShortcut {
                id: format!("custom-{}", now_epoch_ms()),
                name,
                path,
                is_default: false,
            };
            gl.games.push(ng);
            save_user_games(&s.ctx, &gl.games);
            gl.name_edit.clear();
            gl.path_edit.clear();
            gl.draft_name_saved.clear();
            gl.draft_path_saved.clear();
            ql_del(&s.ctx, DRAFT_NAME_KEY);
            ql_del(&s.ctx, DRAFT_PATH_KEY);
            // Allow icon retry for newly added game.
            gl.icon_failed.clear();
            gl.add_modal_open = false;
        },
    ));

    Some(modal_shell(
        448.0,
        modal_bg,
        None,
        0.88,
        Some(modal_header(
            &t("gameLauncher.addGame"),
            20.0,
            600.0,
            None,
            None,
            title_color,
        )),
        body,
        8.0,
        Some(footer),
        true,
        s,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.home.gl.add_modal_open = false;
        },
    ))
}
