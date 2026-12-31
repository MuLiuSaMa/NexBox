//! Shared Dynamic Island renderer + smooth phase state machine.
//! 1:1 port of `DynamicIslandHost`, `MusicIslandContent`, `GameTunnelIslandContent`,
//! `StatusIcon`, `SemanticIcon`, `StatusSymbol`, `CoverThumb` and control icons from
//! `src/components/ui/dynamic-island.tsx`.
//!
//! Both the main-window embedded host (`shell::dynamic_island::host_view`) and the desktop
//! `dynamic-island` window (`views::island::view`) render through this module.
//! All corner radii stay standard `round` (never `.continuous_corners()`), and glass mode
//! never uses outer box shadows (only 4-layer inset highlights + thin border + backdrop blur).

use std::cell::RefCell;
use std::f32::consts::{PI, TAU};
use std::hash::{Hash, Hasher};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, OnceLock};
use std::time::{Duration, Instant};

use rune::{
    col, el, icon, row, text, Anim, BackdropBlur, Color, Cursor, Curve, Easing, El, LineCap, LineJoin,
    Live, LoopSpec, Path, Shape, Spring, StrokeStyle, SurfaceFit, TextStyle, Transition, Tx, Cx,
};

use super::bridges;
use super::desktop_ctl;
use super::model::{format_music_time, non_empty, now_mono, shorten_message, IslandItem};
use super::store;
use crate::glass;
use crate::icons;
use crate::state::AppState;
use crate::theme::{contrast_text, hex, rgba, ts, ts_lh};

const EXPANDED_WIDTH: f32 = 320.0;
const MUSIC_COLLAPSED_WIDTH: f32 = 200.0;
const MUSIC_EXPANDED_HEIGHT: f32 = 150.0;
const TUNNEL_COLLAPSED_WIDTH: f32 = 168.0;
const TUNNEL_EXPANDED_HEIGHT: f32 = 106.0;

/// Shape-morph spring for pill geometry and corner radius (`duration 0.3`, slight bounce).
const PILL_SPRING: Spring = Spring::new(0.3, 0.16);

/// Exact curve from React `MusicIslandContent` shared cover / song name (`duration: 0.3`, `[0.22, 0.61, 0.36, 1]`).
fn content_curve() -> Curve {
    Curve::tween(0.3, Easing::cubic(0.22, 0.61, 0.36, 1.0))
}

/* ------------------------------------------------------------------ */
/* Phase state machine (`playAppear`/`playReplace`/`playDismiss`/       */
/* `playExpand`/`playCollapse` sequenced like React's `chainRef`)       */
/* ------------------------------------------------------------------ */

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Phase {
    Idle,
    AppearCircle,
    AppearGrow,
    ReplaceShrink,
    ReplaceGrow,
    Steady,
    Expanding,
    Collapsing,
    DismissShrink,
    DismissFade,
}

#[derive(Clone)]
struct HostVisual {
    phase: Phase,
    phase_t0: f64,
    displayed: Option<IslandItem>,
    last_revision: u64,
    expanded_state: bool,
    text_visible: bool,
    fold_visible: bool,
    expanded_text_visible: bool,
}

impl Default for HostVisual {
    fn default() -> Self {
        Self {
            phase: Phase::Idle,
            phase_t0: 0.0,
            displayed: None,
            last_revision: 0,
            expanded_state: false,
            text_visible: true,
            fold_visible: true,
            expanded_text_visible: false,
        }
    }
}

thread_local! {
    static HV_EMBED: RefCell<HostVisual> = RefCell::new(HostVisual::default());
    static HV_DESKTOP: RefCell<HostVisual> = RefCell::new(HostVisual::default());
    static PROG_TICK_EMBED: RefCell<f64> = const { RefCell::new(0.0) };
    static PROG_TICK_DESKTOP: RefCell<f64> = const { RefCell::new(0.0) };
    static DATA_SIG_DESKTOP: RefCell<u64> = const { RefCell::new(0) };
}

fn phase_duration(p: Phase) -> Option<f64> {
    match p {
        // AppearCircle: single-frame initial circle layout anchor (no pause), then synchronous expand.
        Phase::AppearCircle => Some(0.016),
        Phase::AppearGrow => Some(0.26),
        Phase::ReplaceShrink => Some(0.22),
        Phase::ReplaceGrow => Some(0.26),
        Phase::Expanding => Some(0.26),
        Phase::Collapsing => Some(0.26),
        Phase::DismissShrink => Some(0.22),
        // DismissFade: the circle shrinks to scale 0 (pure shrink-out, no fade-out), then Idle removes it.
        Phase::DismissFade => Some(0.2),
        Phase::Idle | Phase::Steady => None,
    }
}

fn next_boundary_ms(hv: &HostVisual, now: f64) -> Option<f64> {
    let dur = phase_duration(hv.phase)?;
    Some(((hv.phase_t0 + dur - now) * 1000.0).max(2.0))
}

fn enter_phase(hv: &mut HostVisual, phase: Phase, t0: f64) {
    hv.phase = phase;
    hv.phase_t0 = t0;
    match phase {
        Phase::AppearCircle | Phase::ReplaceShrink | Phase::DismissShrink | Phase::DismissFade => {
            hv.expanded_state = false;
            hv.text_visible = false;
            hv.fold_visible = false;
            hv.expanded_text_visible = false;
        }
        Phase::AppearGrow | Phase::ReplaceGrow => {
            hv.text_visible = true;
            // 膨胀展开的同一时刻就让折叠内容淡入，不再等空壳膨胀完（Steady）才显示内容。
            hv.fold_visible = true;
        }
        Phase::Expanding => {
            hv.expanded_state = true;
            hv.fold_visible = false;
            hv.expanded_text_visible = false;
            if hv.displayed.as_ref().and_then(|d| d.kind.as_ref()).is_some() {
                hv.text_visible = false;
            }
        }
        Phase::Collapsing => {
            let custom = hv.displayed.as_ref().and_then(|d| d.kind.as_ref()).is_some();
            hv.expanded_state = false;
            hv.expanded_text_visible = false;
            // Custom fold layer fades back in right away; normal short text waits for shrink to finish.
            hv.fold_visible = custom;
            hv.text_visible = false;
        }
        Phase::Steady => enter_steady(hv, hv.expanded_state, t0),
        Phase::Idle => {
            hv.expanded_state = false;
            hv.text_visible = true;
            hv.fold_visible = true;
            hv.expanded_text_visible = false;
        }
    }
}

fn enter_steady(hv: &mut HostVisual, expanded: bool, t0: f64) {
    hv.phase = Phase::Steady;
    hv.phase_t0 = t0;
    hv.expanded_state = expanded;
    if expanded {
        hv.text_visible = false;
        hv.fold_visible = false;
        hv.expanded_text_visible = true;
    } else {
        hv.text_visible = true;
        hv.fold_visible = true;
        hv.expanded_text_visible = false;
    }
}

fn enter_idle(hv: &mut HostVisual, now: f64) {
    hv.phase = Phase::Idle;
    hv.phase_t0 = now;
    hv.displayed = None;
    hv.last_revision = 0;
    hv.expanded_state = false;
    hv.text_visible = true;
    hv.fold_visible = true;
    hv.expanded_text_visible = false;
}

fn apply_expand_intent(hv: &mut HostVisual, expanded_flag: bool, now: f64) {
    let can_transition = matches!(hv.phase, Phase::Steady | Phase::Expanding | Phase::Collapsing)
        || (matches!(hv.phase, Phase::AppearGrow | Phase::ReplaceGrow) && expanded_flag);
    if can_transition && expanded_flag != hv.expanded_state {
        enter_phase(hv, if expanded_flag { Phase::Expanding } else { Phase::Collapsing }, now);
    }
}

/// Advance `hv` from poll only (never from `view`). Returns `reset_s_expanded`.
/// Timed boundaries advance by exact durations (`phase_t0 += dur`) so timer wake latency never accumulates drift.
fn advance_hv(
    hv: &mut HostVisual,
    store_item: Option<IslandItem>,
    rev: u64,
    now: f64,
    expanded_flag: bool,
) -> bool {
    let mut reset_s_expanded = false;

    // Dismiss sequence runs to completion; arrivals during dismiss appear right after (React chainRef).
    if matches!(hv.phase, Phase::DismissShrink | Phase::DismissFade) {
        reset_s_expanded = true;
        for _ in 0..4 {
            let Some(dur) = phase_duration(hv.phase) else { break };
            if now - hv.phase_t0 < dur { break; }
            let mut next_t0 = hv.phase_t0 + dur;
            if now - next_t0 > 1.0 { next_t0 = now; }
            if hv.phase == Phase::DismissShrink {
                enter_phase(hv, Phase::DismissFade, next_t0);
            } else {
                enter_idle(hv, now);
                break;
            }
        }
        if hv.phase != Phase::Idle {
            return reset_s_expanded;
        }
    }

    if hv.phase == Phase::Idle {
        if let Some(it) = store_item {
            hv.displayed = Some(it);
            hv.last_revision = rev;
            enter_phase(hv, Phase::AppearCircle, now);
            return true;
        }
        return false;
    }

    let Some(it) = store_item else {
        enter_phase(hv, Phase::DismissShrink, now);
        return true;
    };

    let id_changed = hv.displayed.as_ref().map(|d| d.id.as_str()) != Some(it.id.as_str());
    let rev_changed = rev != hv.last_revision;
    if id_changed || rev_changed {
        hv.last_revision = rev;
        if hv.expanded_state {
            // Expanded: swap content in place, keep expanded geometry (React `playReplace` expanded branch).
            hv.displayed = Some(it.clone());
        } else if hv.phase == Phase::AppearCircle {
            // Still in circle phase: icon/title can update in place without restarting circle timer.
            hv.displayed = Some(it.clone());
        } else if hv.phase == Phase::ReplaceShrink {
            // Keep old content during shrink; swap happens at the circle boundary below.
        } else if matches!(hv.phase, Phase::AppearGrow | Phase::ReplaceGrow) {
            // Grow already in flight: retarget width smoothly on the running spring.
            hv.displayed = Some(it.clone());
        } else {
            enter_phase(hv, Phase::ReplaceShrink, now);
        }
    } else if let Some(d) = hv.displayed.as_mut() {
        // Silent field sync (`updatePersistent` with `animate=false` keeps `revision` unchanged).
        if d.id == it.id {
            *d = it.clone();
        }
    }

    apply_expand_intent(hv, expanded_flag, now);

    for _ in 0..8 {
        let Some(dur) = phase_duration(hv.phase) else { break };
        if now - hv.phase_t0 < dur { break; }
        let mut next_t0 = hv.phase_t0 + dur;
        if now - next_t0 > 1.0 { next_t0 = now; }
        match hv.phase {
            Phase::AppearCircle => enter_phase(hv, Phase::AppearGrow, next_t0),
            Phase::AppearGrow => enter_steady(hv, false, next_t0),
            Phase::ReplaceShrink => {
                hv.displayed = Some(it.clone());
                enter_phase(hv, Phase::ReplaceGrow, next_t0);
            }
            Phase::ReplaceGrow => enter_steady(hv, false, next_t0),
            Phase::Expanding => enter_steady(hv, true, next_t0),
            Phase::Collapsing => enter_steady(hv, false, next_t0),
            _ => break,
        }
    }

    apply_expand_intent(hv, expanded_flag, now);
    reset_s_expanded
}

#[derive(Clone)]
struct HvRender {
    displayed: Option<IslandItem>,
    phase: Phase,
    expanded_state: bool,
    text_visible: bool,
    fold_visible: bool,
    expanded_text_visible: bool,
}

fn snapshot_hv(hv: &HostVisual) -> HvRender {
    HvRender {
        displayed: hv.displayed.clone(),
        phase: hv.phase,
        expanded_state: hv.expanded_state,
        text_visible: hv.text_visible,
        fold_visible: hv.fold_visible,
        expanded_text_visible: hv.expanded_text_visible,
    }
}

#[derive(PartialEq)]
struct HvSig {
    phase: Phase,
    expanded_state: bool,
    text_visible: bool,
    fold_visible: bool,
    expanded_text_visible: bool,
    displayed_remote: Option<super::model::RemoteItem>,
}

impl HvSig {
    fn of(hv: &HostVisual) -> Self {
        Self {
            phase: hv.phase,
            expanded_state: hv.expanded_state,
            text_visible: hv.text_visible,
            fold_visible: hv.fold_visible,
            expanded_text_visible: hv.expanded_text_visible,
            displayed_remote: hv.displayed.as_ref().map(|it| it.to_remote()),
        }
    }
}

struct HvAdvanceOut {
    sig_changed: bool,
    reset_s_expanded: bool,
    next_phase_ms: Option<f64>,
    progress_active: bool,
    wave_active: bool,
}

fn step_host(hv: &mut HostVisual, store_item: Option<IslandItem>, rev: u64, now: f64, expanded_flag: bool, playing: bool) -> HvAdvanceOut {
    let before = HvSig::of(hv);
    let reset_s_expanded = advance_hv(hv, store_item, rev, now, expanded_flag);
    let after = HvSig::of(hv);
    let snap = snapshot_hv(hv);

    let is_music = snap.displayed.as_ref().and_then(|it| it.kind.as_deref()) == Some("music");
    let music_fold = is_music && snap.fold_visible && !snap.expanded_state && snap.phase != Phase::Idle;
    let music_exp = is_music && snap.expanded_text_visible && snap.expanded_state;

    HvAdvanceOut {
        sig_changed: before != after,
        reset_s_expanded,
        next_phase_ms: next_boundary_ms(hv, now),
        progress_active: playing && music_exp,
        wave_active: playing && (music_fold || music_exp),
    }
}

pub fn desktop_has_displayed() -> bool {
    HV_DESKTOP.with(|c| c.borrow().displayed.is_some())
}

pub struct HostPollSummary {
    pub changed: bool,
    pub any_transitioning: bool,
    pub next_phase_ms: Option<f64>,
    pub music_progress_active: bool,
}

/// Embedded host poll (runs in main window `app_poll`). Desktop window advances `HV_DESKTOP` in its own `poll`.
pub fn poll_hosts(s: &mut AppState, now: f64, embed_visible: bool, remote_mode: bool) -> HostPollSummary {
    let playing = if bridges::is_external_track(s) {
        s.pages.music.music.external_playing
    } else {
        s.pages.music.music.is_playing
    };

    if remote_mode {
        let changed = HV_EMBED.with(|c| {
            let mut hv = c.borrow_mut();
            if hv.phase == Phase::Idle && hv.displayed.is_none() { return false; }
            enter_idle(&mut hv, now);
            true
        });
        wave::set_embed_active(false);
        return HostPollSummary {
            changed,
            any_transitioning: false,
            next_phase_ms: None,
            music_progress_active: false,
        };
    }

    let store_item = store::current_item_clone();
    let rev = store::store_revision();
    let out = HV_EMBED.with(|c| step_host(&mut c.borrow_mut(), store_item, rev, now, s.island_expanded, playing));

    let mut s_changed = false;
    if out.reset_s_expanded && s.island_expanded {
        s.island_expanded = false;
        s_changed = true;
    }

    let embed_active = embed_visible;
    let wave_on = embed_active && out.wave_active;
    wave::set_embed_active(wave_on);

    let progress_due = if embed_active && out.progress_active {
        PROG_TICK_EMBED.with(|c| {
            let mut last = c.borrow_mut();
            if now - *last >= 0.03 {
                *last = now;
                true
            } else {
                false
            }
        })
    } else {
        false
    };

    HostPollSummary {
        changed: out.sig_changed || s_changed || progress_due,
        any_transitioning: embed_active && out.next_phase_ms.is_some(),
        next_phase_ms: if embed_active { out.next_phase_ms } else { None },
        music_progress_active: embed_active && out.progress_active,
    }
}

/// Desktop island window's own per-window `poll` (`SharedWindowSpec::poll`).
/// Advances `HV_DESKTOP` on the desktop window's frame loop so its springs & transitions run at
/// display refresh rate even when the main window is hidden, resting, or busy. Uses `local_only`
/// for desktop-only visual updates so main window is not needlessly rebuilt.
pub fn desktop_island_poll(s: &mut AppState, _now: f64, tx: &mut Tx) -> bool {
    let now = now_mono();
    let playing = if bridges::is_external_track(s) {
        s.pages.music.music.external_playing
    } else {
        s.pages.music.music.is_playing
    };
    let desktop_visible = desktop_ctl::is_desktop_visible();
    let store_item = store::current_item_clone();
    let rev = store::store_revision();

    let out = HV_DESKTOP.with(|c| step_host(&mut c.borrow_mut(), store_item, rev, now, s.island_expanded, playing));
    wave::set_desktop_active(desktop_visible && out.wave_active);

    let mut s_mutated = false;
    if out.reset_s_expanded && s.island_expanded {
        s.island_expanded = false;
        s_mutated = true;
    }

    // Fingerprint non-HvSig inputs read by desktop view (play state, song, progress bar, like state).
    let data_sig = desktop_data_signature(s);
    let data_changed = DATA_SIG_DESKTOP.with(|c| {
        let mut prev = c.borrow_mut();
        let changed = *prev != 0 && *prev != data_sig;
        *prev = data_sig;
        changed
    });

    let progress_due = if desktop_visible && out.progress_active {
        PROG_TICK_DESKTOP.with(|c| {
            let mut last = c.borrow_mut();
            if now - *last >= 0.03 {
                *last = now;
                true
            } else {
                false
            }
        })
    } else {
        false
    };

    let has_content = store::current_id().is_some() && desktop_has_displayed();
    let through_changed = desktop_ctl::tick_desktop_mouse_through(s, has_content);
    if through_changed {
        s_mutated = true;
    }

    let changed = out.sig_changed || data_changed || progress_due || s_mutated;

    let mut wake_ms: f64 = if desktop_visible { 60.0 } else { 400.0 };
    if let Some(ms) = out.next_phase_ms {
        if desktop_visible { wake_ms = wake_ms.min(ms); }
    }
    if desktop_visible && out.progress_active {
        wake_ms = wake_ms.min(33.0);
    }
    if let Some(due) = store::next_close_deadline() {
        wake_ms = wake_ms.min(((due - now) * 1000.0).max(5.0).min(500.0));
    }
    tx.wake_after(Duration::from_millis(wake_ms.round().max(2.0) as u64));

    if changed {
        if !tx.input_waiting {
            tx.animated();
        }
        if !s_mutated {
            tx.local_only();
        }
    }
    changed
}

fn desktop_data_signature(s: &AppState) -> u64 {
    let mut h = std::collections::hash_map::DefaultHasher::new();
    let m = &s.pages.music.music;
    m.is_playing.hash(&mut h);
    m.external_playing.hash(&mut h);
    m.current_song.as_ref().map(|c| (&c.name, &c.artist)).hash(&mut h);
    bridges::ext_title(s).hash(&mut h);
    bridges::ext_artist(s).hash(&mut h);
    bridges::is_external_track(s).hash(&mut h);
    s.dark.hash(&mut h);
    (s.accent.r.to_bits(), s.accent.g.to_bits(), s.accent.b.to_bits()).hash(&mut h);
    s.glass_on.hash(&mut h);
    s.island_snapshot.get("liked").map(|v| v.to_string()).hash(&mut h);
    h.finish()
}

/* ------------------------------------------------------------------ */
/* Waveform Live bindings (`live_h_frac` driven without view rebuilds)   */
/* ------------------------------------------------------------------ */

struct WaveShared {
    fold: [Live<f32>; 5],
    wide: [Live<f32>; 5],
}

struct WaveCtl {
    embed_on: bool,
    desktop_on: bool,
}

struct WaveEngine {
    shared: Arc<WaveShared>,
    ctl: Arc<(Mutex<WaveCtl>, Condvar)>,
}

static WAVE: OnceLock<Arc<WaveEngine>> = OnceLock::new();
static WAVE_EMBED_ON: AtomicBool = AtomicBool::new(false);
static WAVE_DESKTOP_ON: AtomicBool = AtomicBool::new(false);

fn wave_engine() -> &'static Arc<WaveEngine> {
    WAVE.get_or_init(|| {
        let fold_min = 3.0f32 / 13.0f32;
        let wide_min = 4.0f32 / 20.0f32;
        let shared = Arc::new(WaveShared {
            fold: std::array::from_fn(|_| Live::new(fold_min)),
            wide: std::array::from_fn(|_| Live::new(wide_min)),
        });
        let ctl = Arc::new((Mutex::new(WaveCtl { embed_on: false, desktop_on: false }), Condvar::new()));
        spawn_wave_worker(ctl.clone(), Arc::clone(&shared));
        Arc::new(WaveEngine { shared, ctl })
    })
}

fn wave_set_embed(on: bool) {
    WAVE_EMBED_ON.store(on, Ordering::Relaxed);
    let eng = wave_engine();
    let (lock, cv) = &*eng.ctl;
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    guard.embed_on = on;
    drop(guard);
    cv.notify_one();
}

fn wave_set_desktop(on: bool) {
    WAVE_DESKTOP_ON.store(on, Ordering::Relaxed);
    let eng = wave_engine();
    let (lock, cv) = &*eng.ctl;
    let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
    guard.desktop_on = on;
    drop(guard);
    cv.notify_one();
}

fn spawn_wave_worker(ctl: Arc<(Mutex<WaveCtl>, Condvar)>, shared: Arc<WaveShared>) {
    std::thread::Builder::new()
        .name("island-wave".to_string())
        .spawn(move || {
            let fold_min = 3.0f32 / 13.0f32;
            let wide_min = 4.0f32 / 20.0f32;
            let mut phase_t = 0.0f64;
            let mut last_instant = Instant::now();
            loop {
                let active = {
                    let (lock, cv) = &*ctl;
                    let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
                    if guard.embed_on || guard.desktop_on {
                        drop(guard);
                        true
                    } else {
                        let g = match cv.wait_timeout(guard, Duration::from_millis(200)) {
                            Ok((g, _)) => g,
                            Err(poisoned) => poisoned.into_inner().0,
                        };
                        let on = g.embed_on || g.desktop_on;
                        drop(g);
                        on
                    }
                };
                if !active {
                    last_instant = Instant::now();
                    // Equal bit patterns do not wake windows (`Live::set` no-op on unchanged values).
                    for f in &shared.fold {
                        f.set(fold_min);
                    }
                    for w in &shared.wide {
                        w.set(wide_min);
                    }
                    continue;
                }

                let now = Instant::now();
                let dt = (now - last_instant).as_secs_f64().clamp(0.0, 0.1);
                last_instant = now;
                // Match React `useSongLevels`: t += 0.06 per 60fps frame (~3.6/s).
                phase_t += dt * 3.6;
                let t = phase_t as f32;
                for i in 0..5 {
                    let fi = i as f32;
                    let envelope = 0.5 + 0.5 * (t * 1.7 + fi * 1.1).sin() * (t * 0.9 + fi * 0.7).sin();
                    let ripple = 0.4 * (t * 3.1 + fi * 2.3).sin();
                    let lv = (envelope * 0.7 + ripple * 0.5).clamp(0.06, 1.0);
                    shared.fold[i].set((lv * 13.0).max(3.0) / 13.0);
                    shared.wide[i].set((lv * 20.0).max(4.0) / 20.0);
                }
                std::thread::sleep(Duration::from_millis(16));
            }
        })
        .ok();
}

mod wave {
    use super::*;

    pub fn set_embed_active(on: bool) {
        if WAVE_EMBED_ON.load(Ordering::Relaxed) == on {
            return;
        }
        wave_set_embed(on);
    }

    pub fn set_desktop_active(on: bool) {
        if WAVE_DESKTOP_ON.load(Ordering::Relaxed) == on {
            return;
        }
        wave_set_desktop(on);
    }

    pub fn shared() -> &'static WaveShared {
        wave_engine().shared.as_ref()
    }
}

/* ------------------------------------------------------------------ */
/* Text measurement & SVG shape helpers                                 */
/* ------------------------------------------------------------------ */

fn measure_w(s: &str, style: TextStyle) -> f32 {
    if s.is_empty() { return 0.0; }
    let (w, _) = rune::text::measure(s, &[], style, None);
    if w.is_finite() && w > 0.0 {
        w
    } else {
        // Fallback estimate if font engine is not yet ready.
        let mut sum = 0.0f32;
        for ch in s.chars() {
            if (ch as u32) > 0x2E80 { sum += style.size; }
            else if ch.is_ascii_whitespace() { sum += style.size * 0.3; }
            else { sum += style.size * 0.56; }
        }
        sum
    }
}

fn round_rect_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Path {
    let r = r.min(w * 0.5).min(h * 0.5).max(0.0);
    Path::new()
        .move_to([x + r, y])
        .line_to([x + w - r, y])
        .quad_to([x + w, y], [x + w, y + r])
        .line_to([x + w, y + h - r])
        .quad_to([x + w, y + h], [x + w - r, y + h])
        .line_to([x + r, y + h])
        .quad_to([x, y + h], [x, y + h - r])
        .line_to([x, y + r])
        .quad_to([x, y], [x + r, y])
        .close()
}

fn stroke_style() -> StrokeStyle {
    StrokeStyle::new().with_cap(LineCap::Round).with_join(LineJoin::Round)
}

/* ------------------------------------------------------------------ */
/* StatusIcon / SemanticIcon / StatusSymbol (Rule 63 bare colored icon)  */
/* ------------------------------------------------------------------ */

fn status_palette(status: &str, primary: Color) -> Color {
    match status {
        "success" => hex(0x10B981),
        "error" => hex(0xEF4444),
        "warning" => hex(0xF59E0B),
        "blue" => hex(0x3B82F6),
        _ => primary, // info, loading and unknown default to primaryColor
    }
}

fn semantic_icon_el(key: &str, color: Color) -> Option<El> {
    let e = match key {
        "power" | "zap" => icon(&icons::Zap, 17.0),
        "memory" => icon(&icons::MemoryStick, 17.0),
        "network" => icon(&icons::Globe, 17.0),
        "wifi" => icon(&icons::Wifi, 17.0),
        "cpu" | "gpu" => icon(&icons::Cpu, 17.0),
        "layers" => icon(&icons::Layers, 17.0),
        "disk" => icon(&icons::HardDrive, 17.0),
        "audio" => icon(&icons::AudioWaveform, 17.0),
        "volume" => icon(&icons::Volume2, 17.0),
        "mute" => icon(&icons::VolumeX, 17.0),
        "mic" => icon(&icons::Mic, 17.0),
        "gamepad" => icon(&icons::Gamepad2, 17.0),
        "rocket" => icon(&icons::Rocket, 17.0),
        "sparkles" => icon(&icons::Sparkles, 17.0),
        "shield" => icon(&icons::ShieldCheck, 17.0),
        "target" | "crosshair" => icon(&icons::Crosshair, 17.0),
        "mouse" => icon(&icons::Mouse, 17.0),
        "filter" => icon(&icons::SlidersHorizontal, 17.0),
        "wrench" => icon(&icons::Wrench, 17.0),
        "monitor" => icon(&icons::Monitor, 17.0),
        "music" => icon(&icons::Music, 17.0),
        "download" => icon(&icons::Download, 17.0),
        "upload" => icon(&icons::Upload, 17.0),
        "bluetooth" => icon(&icons::Bluetooth, 17.0),
        "image" => icon(&icons::Image, 17.0),
        "search" => icon(&icons::Search, 17.0),
        "file" => icon(&icons::FileText, 17.0),
        "folder" => icon(&icons::Folder, 17.0),
        "layout" => icon(&icons::LayoutGrid, 17.0),
        "panels" => icon(&icons::PanelsTopLeft, 17.0),
        "gauge" => icon(&icons::Gauge, 17.0),
        "settings" => icon(&icons::Settings, 17.0),
        "keyboard" => icon(&icons::Keyboard, 17.0),
        "clean" | "eraser" => icon(&icons::Eraser, 17.0),
        "trash" => icon(&icons::Trash2, 17.0),
        "copy" => icon(&icons::Copy, 17.0),
        "heart" => icon(&icons::Heart, 17.0),
        "lock" => icon(&icons::Lock, 17.0),
        "unlock" => icon(&icons::Unlock, 17.0),
        "sun" => icon(&icons::Sun, 17.0),
        "moon" => icon(&icons::Moon, 17.0),
        "clock" => icon(&icons::Clock, 17.0),
        "star" => icon(&icons::Star, 17.0),
        "refresh" => icon(&icons::RefreshCw, 17.0),
        "check" => icon(&icons::Check, 17.0),
        "close" => icon(&icons::X, 17.0),
        "info" => icon(&icons::Info, 17.0),
        "warning" => icon(&icons::AlertTriangle, 17.0),
        _ => return None,
    };
    Some(e.color(color).icon_stroke_scale(2.2 / 2.0))
}

fn status_symbol_icon(status: &str, color: Color, size: f32) -> El {
    // 与 SemanticIcon 同尺寸线宽（22 槽位内 17px、stroke 2.2），替换原先 36 画布里缩成几像素的手绘符号。
    let isz = (size * 17.0 / 22.0).max(12.0);
    let e = match status {
        "success" => icon(&icons::Check, isz),
        "error" => icon(&icons::X, isz),
        "warning" => icon(&icons::AlertTriangle, isz),
        _ => icon(&icons::Info, isz),
    };
    e.color(color).icon_stroke_scale(2.2 / 2.0)
}

fn status_icon(status: &str, icon_key: Option<&str>, primary: Color, size: f32) -> El {
    let color = status_palette(status, primary);
    if status == "loading" && icon_key.is_none() {
        let spin_size = size * 0.85;
        let k = spin_size / 24.0;
        let st = stroke_style();
        let track = Path::arc([12.0, 12.0], 9.0, 0.0, TAU).close();
        let arc = Path::from_svg("M12 3a9 9 0 0 1 8.4 5.2");
        let shape = Shape::new()
            .stroke_path_styled(&track, 2.6 * k, &st, color.alpha(0.28))
            .stroke_path_styled(&arc, 2.6 * k, &st, color)
            .view_box(24.0, 24.0);
        return row().size(size, size).center().inert().child(
            el()
                .size(spin_size, spin_size)
                .shape(shape)
                .looping(LoopSpec::rotation(0.9).essential(true)),
        );
    }

    let inner: El = if let Some(k) = icon_key {
        semantic_icon_el(k, color).unwrap_or_else(|| status_symbol_icon(status, color, size))
    } else {
        status_symbol_icon(status, color, size)
    };
    row().size(size, size).center().inert().child(inner)
}

/* ------------------------------------------------------------------ */
/* Music control SVG icons (exact path data from dynamic-island.tsx)     */
/* ------------------------------------------------------------------ */

fn m_play_shape(color: Color) -> Shape {
    let p = Path::from_svg("M 8 5 Q 7 4 6 5 L 6 19 Q 7 20 8 19 L 19 13 Q 20 12 19 11 Z");
    Shape::new().fill_path(&p, color).view_box(24.0, 24.0)
}

fn m_pause_shape(color: Color) -> Shape {
    let p1 = round_rect_path(6.0, 4.0, 4.0, 16.0, 2.0);
    let p2 = round_rect_path(14.0, 4.0, 4.0, 16.0, 2.0);
    Shape::new().fill_path(&p1, color).fill_path(&p2, color).view_box(24.0, 24.0)
}

fn m_skip_back_shape(color: Color, size: f32) -> Shape {
    let k = size / 24.0;
    let st = stroke_style();
    let bar = round_rect_path(4.0, 5.0, 3.0, 14.0, 1.5);
    let poly = Path::new().move_to([16.0, 6.0]).line_to([8.0, 12.0]).line_to([16.0, 18.0]).close();
    Shape::new()
        .fill_path(&bar, color)
        .fill_path(&poly, color)
        .stroke_path_styled(&poly, 2.5 * k, &st, color)
        .view_box(24.0, 24.0)
}

fn m_skip_fwd_shape(color: Color, size: f32) -> Shape {
    let k = size / 24.0;
    let st = stroke_style();
    let poly = Path::new().move_to([8.0, 6.0]).line_to([16.0, 12.0]).line_to([8.0, 18.0]).close();
    let bar = round_rect_path(17.0, 5.0, 3.0, 14.0, 1.5);
    Shape::new()
        .fill_path(&poly, color)
        .stroke_path_styled(&poly, 2.5 * k, &st, color)
        .fill_path(&bar, color)
        .view_box(24.0, 24.0)
}

fn m_open_player_shape(color: Color, size: f32) -> Shape {
    let k = size / 24.0;
    let st = stroke_style();
    let a = Path::new().move_to([9.0, 4.0]).line_to([4.0, 4.0]).line_to([4.0, 9.0]);
    let b = Path::new().move_to([15.0, 4.0]).line_to([20.0, 4.0]).line_to([20.0, 9.0]);
    let c = Path::new().move_to([9.0, 20.0]).line_to([4.0, 20.0]).line_to([4.0, 15.0]);
    let d = Path::new().move_to([15.0, 20.0]).line_to([20.0, 20.0]).line_to([20.0, 15.0]);
    Shape::new()
        .stroke_path_styled(&a, 2.5 * k, &st, color)
        .stroke_path_styled(&b, 2.5 * k, &st, color)
        .stroke_path_styled(&c, 2.5 * k, &st, color)
        .stroke_path_styled(&d, 2.5 * k, &st, color)
        .view_box(24.0, 24.0)
}

fn heart_shape(liked: bool, color: Color, size: f32) -> Shape {
    let k = size / 24.0;
    let st = stroke_style();
    let p = Path::from_svg("M2 9.5a5.5 5.5 0 0 1 9.591-3.676.56.56 0 0 1 .818 0A5.49 5.49 0 0 1 22 9.5c0 2.29-1.5 4-3 5.5l-5.492 5.313a2 2 0 0 1-3 .019L5 15c-1.5-1.5-3-3.2-3-5.5Z");
    if liked {
        Shape::new().fill_path(&p, color).stroke_path_styled(&p, 2.2 * k, &st, color).view_box(24.0, 24.0)
    } else {
        Shape::new().stroke_path_styled(&p, 2.2 * k, &st, color).view_box(24.0, 24.0)
    }
}

fn control_btn(label: &str, icon_el: El, cb: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    row()
        .size(30.0, 30.0)
        .center()
        .cursor(Cursor::Default)
        .help(label.to_string())
        .on_press(move |s: &mut AppState, tx: &mut Tx| cb(s, tx))
        .child(icon_el)
}

fn load_cover_px(url: &str) -> Option<rune::Pixels> {
    if url.is_empty() || url.starts_with("blob:") { return None; }
    if tokio::runtime::Handle::try_current().is_err() { return None; }
    crate::images::ImgCache::global().and_then(|c| c.resolve(url, 48.0))
}

fn cover_thumb(cover_url: &str, size: f32, accent: Color) -> El {
    let r = (size * 0.18).max(4.0);
    if cover_url.is_empty() {
        return el()
            .size(size, size)
            .radius(r)
            .linear_gradient(3.0 * PI / 4.0, &[(0.0, accent), (1.0, accent.alpha(0.53))])
            .center()
            .inert()
            .child(icon(&icons::Music, size * 0.5).color(contrast_text(accent)).icon_stroke_scale(2.4 / 2.0));
    }
    let mut c = el().size(size, size).radius(r).clip_rounded(r).fill(rgba(0, 0, 0, 0.12)).inert();
    if let Some(px) = load_cover_px(cover_url) {
        c = c.child(el().size(size, size).pixels_fit(&px, SurfaceFit::Fill));
    }
    c
}

/* ------------------------------------------------------------------ */
/* Content builders                                                     */
/* ------------------------------------------------------------------ */

struct Palette {
    title: Color,
    desc: Color,
    bar_track: Color,
    accent: Color,
}

fn detail_strings(it: &IslandItem) -> (String, Option<String>) {
    let title = non_empty(&it.title).or_else(|| non_empty(&it.description)).unwrap_or("").to_string();
    let desc = match (non_empty(&it.title), non_empty(&it.description)) {
        (Some(_), Some(d)) => Some(d.to_string()),
        _ => None,
    };
    (title, desc)
}

fn build_normal_content(it: &IslandItem, hvr: &HvRender, _w: f32, _h: f32, pal: &Palette) -> El {
    let kind_str = "normal";
    let collapsed_text = shorten_message(non_empty(&it.title).or_else(|| non_empty(&it.description)).unwrap_or(""));
    let text_style = ts_lh(11.5, 600.0, 16.0);
    let raw_tw = measure_w(&collapsed_text, text_style);
    let tw = raw_tw.min(120.0).max(0.0);
    let fold_w = 30.0 + tw; // spacer 12 + gap 8 + text + pr 10 = 30 + tw

    // React line 2253: `textVisible && !expanded ? 1 : 0`.
    let text_op = if hvr.text_visible && !hvr.expanded_state { 1.0 } else { 0.0 };
    let exp_op = if hvr.expanded_state && hvr.expanded_text_visible { 1.0 } else { 0.0 };

    // 1) Bare StatusIcon at x=4, vertically centered (never intercepts pointer).
    let icon_layer = row()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .pl(4.0)
        .items_center()
        .frame_motion(Anim::INSTANT)
        .inert()
        .child(status_icon(&it.status, it.icon_key.as_deref(), pal.accent, 22.0));

    // 2) Folded short text (single line, trailing fade on overflow). Layout snaps to target
    // (`frame_motion(INSTANT)`); pill's own animated rounded clip reveals/hides it like React.
    let fold_text = text(collapsed_text)
        .w(tw)
        .font(text_style)
        .color(pal.title)
        .truncate_fade()
        .frame_motion(Anim::INSTANT)
        .inert();
    let fold_layer = row()
        .pin(Some(26.0), Some(0.0), None, Some(0.0))
        .w(if hvr.expanded_state { 0.0 } else { fold_w })
        .items_center()
        .gap(8.0)
        .pr(10.0)
        .clip_x()
        .inert()
        .opacity(text_op)
        .opacity_motion(Curve::tween(0.16, Easing::EASE_OUT))
        .frame_motion(Anim::INSTANT)
        .child(el().w(12.0).h(1.0).inert())
        .child(fold_text);

    // 3) Expanded layer (left 26 after icon wrapper, width 294, clipped by pill's rounded rect).
    let inner_w = 278.0; // 294 - pl(4) - pr(12)
    let mut exp_body = col().w(inner_w).justify_center();

    if it.persistent {
        let mut row_el = row().w(inner_w).items_center().gap(10.0);
        if let Some(prog) = it.progress {
            let p_clamped = prog.clamp(0.0, 100.0);
            let pct_s = format!("{}%", p_clamped.round() as i64);
            let pct_w = measure_w(&pct_s, ts(10.5, 700.0)).max(12.0);
            let desc_s = match (&it.title, &it.description) {
                (Some(t), Some(d)) if !t.is_empty() && !d.is_empty() => Some(d.clone()),
                _ => None,
            };
            let desc_w = desc_s.as_ref().map(|d| measure_w(d, ts(11.0, 600.0))).unwrap_or(0.0);
            let gaps_w = if desc_s.is_some() { 20.0 } else { 10.0 };
            let bar_w = (inner_w - pct_w - desc_w - gaps_w).max(20.0);
            let fill_w = (bar_w * p_clamped / 100.0).clamp(0.0, bar_w);
            let bar = el().w(bar_w).h(7.0).radius(999.0).fill(pal.bar_track).clip_rounded(999.0)
                .child(el().w(fill_w).h(7.0).radius(999.0).fill(pal.accent).motion(Spring::new(0.2, 0.0)));
            row_el = row_el.child(bar).child(
                text(pct_s).font(ts(10.5, 700.0)).color(pal.title).font_features([(*b"tnum", 1u16)]),
            );
            if let Some(d) = desc_s {
                row_el = row_el.child(text(d).font(ts(11.0, 600.0)).color(pal.desc));
            }
        } else {
            let (detail_title, detail_desc) = detail_strings(it);
            row_el = row_el.child(text(detail_title).grow(1.0).min_w(0.0).font(ts(12.0, 700.0)).color(pal.title).truncate());
            if let Some(d) = detail_desc {
                row_el = row_el.child(text(d).font(ts(11.0, 600.0)).color(pal.desc));
            }
        }
        exp_body = exp_body.child(row_el);
    } else if let Some(prog) = it.progress {
        let p_clamped = prog.clamp(0.0, 100.0);
        let pct_s = format!("{}%", p_clamped.round() as i64);
        let pct_w = measure_w(&pct_s, ts(10.5, 700.0)).max(12.0);
        let bar_w = (inner_w - pct_w - 8.0).max(20.0);
        let fill_w = (bar_w * p_clamped / 100.0).clamp(0.0, bar_w);
        let (detail_title, detail_desc) = detail_strings(it);
        let mut title_row = row().w(inner_w).items_baseline().gap(10.0).child(
            text(detail_title).shrink().font(ts(12.0, 700.0)).color(pal.title).truncate(),
        );
        if let Some(d) = detail_desc {
            title_row = title_row.child(text(d).font(ts(10.5, 400.0)).color(pal.desc));
        }
        let bar = el().w(bar_w).h(6.0).radius(999.0).fill(pal.bar_track).clip_rounded(999.0)
            .child(el().w(fill_w).h(6.0).radius(999.0).fill(pal.accent).motion(Spring::new(0.2, 0.0)));
        let bar_row = row().w(inner_w).items_center().gap(8.0).child(bar).child(
            text(pct_s).font(ts(10.5, 700.0)).color(pal.title).font_features([(*b"tnum", 1u16)]),
        );
        exp_body = exp_body.gap(4.0).child(title_row).child(bar_row);
    } else {
        let (detail_title, detail_desc) = detail_strings(it);
        if let Some(d) = detail_desc {
            exp_body = exp_body.gap(4.0).child(
                text(detail_title).w(inner_w).font(ts(12.0, 700.0)).color(pal.title).truncate(),
            );
            exp_body = exp_body.child(text(d).font(ts_lh(10.5, 400.0, 14.2)).color(pal.desc).max_h(30.0).wrap());
        } else {
            // 无描述的单行提示：图标在左，文字靠右（React `marginLeft: auto`）。
            exp_body = exp_body.items_end().child(
                text(detail_title).max_w(inner_w).font(ts(12.0, 700.0)).color(pal.title).truncate(),
            );
        }
    }

    let exp_wrap = row()
        .pin(Some(26.0), Some(0.0), None, Some(0.0))
        .w(if hvr.expanded_state { 294.0 } else { 0.0 })
        .pl(4.0)
        .pr(12.0)
        .items_center()
        .clip_x()
        .inert()
        .opacity(exp_op)
        .opacity_motion(Curve::tween(0.18, Easing::EASE_OUT))
        .frame_motion(Anim::INSTANT)
        .child(exp_body);

    el()
        .key(format!("nb-island-content-{kind_str}"))
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .child(icon_layer)
        .child(fold_layer)
        .child(exp_wrap)
}

fn build_music_content(s: &AppState, is_desktop: bool, hvr: &HvRender, pal: &Palette, fold_op: f32, _exp_op: f32) -> El {
    let is_external = bridges::is_external_track(s);
    let playing = if is_external { s.pages.music.music.external_playing } else { s.pages.music.music.is_playing };
    let expanded = hvr.expanded_state;

    let title_str = if is_external {
        bridges::ext_title(s).unwrap_or_default()
    } else {
        s.pages.music.music.current_song.as_ref().map(|s| s.name.clone()).unwrap_or_default()
    };
    let artist_str = if is_external {
        let a = bridges::ext_artist(s);
        if a.is_empty() { "未知歌手".to_string() } else { a }
    } else if let Some(song) = &s.pages.music.music.current_song {
        if !song.artist.is_empty() {
            song.artist.clone()
        } else if !song.artists.is_empty() {
            song.artists.iter().map(|a| a.name.as_str()).collect::<Vec<_>>().join(" / ")
        } else {
            "未知歌手".to_string()
        }
    } else {
        "未知歌手".to_string()
    };

    let display_time = if is_external { bridges::external_display_time(s) } else { bridges::internal_display_time(s) };
    let duration_sec = if is_external { bridges::ext_duration_sec(s) } else { bridges::internal_duration_sec(s) };
    let progress = if duration_sec > 0.0 { (display_time / duration_sec).clamp(0.0, 1.0) } else { 0.0 };
    let fill_frac = if is_external {
        progress
    } else if let Some(sf) = bridges::current_seek_frac() {
        sf as f64
    } else {
        progress
    };

    let cover_url = bridges::music_cover_url(s, is_external, is_desktop);
    let wave = wave::shared();

    // Shared cover: fixed 48×48 layout, animated offset + scale around top-left (React `coverPos`).
    let (cx_pos, cy_pos, c_scale): (f32, f32, f32) = if expanded { (16.0, 12.0, 1.0) } else { (10.0, 3.0, 0.5) };
    let cover = el()
        .key("nb-music-cover")
        .pin(Some(0.0), Some(0.0), None, None)
        .size(48.0, 48.0)
        .offset(cx_pos, cy_pos)
        .scale(c_scale)
        .origin(0.0, 0.0)
        .frame_motion(Anim::INSTANT)
        .offset_motion(content_curve())
        .scale_motion(content_curve())
        .inert()
        .child(cover_thumb(&cover_url, 48.0, pal.accent));

    // Shared song name: fixed 15px font, animated offset + scale (React `namePos`: scale 0.73 ≈ 10.95px).
    // Transform scaling avoids per-frame font-size re-rasterization jumps and position springs fighting layout.
    let name_scale: f32 = if expanded { 1.0 } else { 0.73 };
    let (nx, ny) = if expanded { (74.0, 12.0) } else { (44.0, 8.0) };
    let song_name = text(title_str)
        .key("nb-music-title")
        .pin(Some(0.0), Some(0.0), None, None)
        .offset(nx, ny)
        .max_w(if expanded { 224.0 } else { 118.0 })
        .font(ts_lh(15.0, 700.0, 18.0))
        .color(pal.title)
        .truncate()
        .scale(name_scale)
        .origin(0.0, 0.0)
        .frame_motion(Anim::INSTANT)
        .offset_motion(content_curve())
        .scale_motion(content_curve())
        .inert();

    // Fold waveform: 5 persistent bars driven by `Live` via `live_h_frac` at native display refresh
    // with zero view rebuilds and zero element remounts on fold/unfold. Min 3px, max 13px, round caps.
    let mut wf_row = row().w(22.5).h(16.0).items_center().gap(2.5);
    for i in 0..5 {
        wf_row = wf_row.child(
            el()
                .w(2.5)
                .h(13.0)
                .radius(1.25)
                .fill(pal.title.alpha(0.85))
                .live_h_frac(&wave.fold[i])
                .inert(),
        );
    }
    let wf = wf_row
        .pin(None, Some(7.0), Some(10.0), None)
        .frame_motion(Anim::INSTANT)
        .inert()
        .opacity(fold_op)
        .opacity_motion(Curve::tween(0.18, Easing::EASE_OUT));

    // Expanded content: column, padding "32px 16px 10px", gap 12.
    let mut exp_col = col()
        .w_full()
        .h_full()
        .pt(32.0)
        .px(16.0)
        .pb(10.0)
        .gap(12.0)
        .frame_motion(Anim::INSTANT)
        .child(text(artist_str).ml(60.0).font(ts(12.0, 500.0)).color(pal.desc).truncate());

    if is_external && duration_sec <= 0.0 {
        let mut wide = row()
            .h(22.0)
            .mt(6.0)
            .mx(12.0)
            .items_center()
            .justify_between()
            .on_press(|_s: &mut AppState, _tx: &mut Tx| {});
        for i in 0..24 {
            wide = wide.child(
                el()
                    .w(3.0)
                    .h(20.0)
                    .radius(1.5)
                    .fill(pal.accent.alpha(0.9))
                    .live_h_frac(&wave.wide[i % 5])
                    .inert(),
            );
        }
        exp_col = exp_col.child(wide);
    } else {
        let fill_w = (216.0 * fill_frac.clamp(0.0, 1.0)) as f32;
        let bar_visual = row()
            .w(216.0)
            .h(4.0)
            .radius(999.0)
            .fill(pal.bar_track)
            .clip_rounded(999.0)
            .inert()
            .child(el().w(fill_w).h(4.0).radius(999.0).fill(pal.accent).motion(Spring::new(0.2, 0.0)));
        let track_hit = el()
            .w(216.0)
            .h(14.0)
            .center()
            .cursor(Cursor::Default)
            .child(bar_visual);
        let track_hit = if !is_external {
            track_hit.on_drag(move |s: &mut AppState, d: &mut rune::Drag, tx: &mut Tx| {
                bridges::on_seek_drag(s, tx, is_desktop, d.phase, d.x, d.w);
                tx.wake_after(Duration::from_millis(30));
            })
        } else {
            track_hit
        };

        let bar_row = row()
            .w_full()
            .h(14.0)
            .mt(14.0)
            .items_center()
            .gap(8.0)
            .on_press(|_s: &mut AppState, _tx: &mut Tx| {})
            .child(
                row().w(28.0).h(14.0).items_center().inert().child(
                    text(format_music_time(display_time)).font(ts_lh(10.0, 600.0, 12.0)).color(pal.desc).font_features([(*b"tnum", 1u16)]),
                ),
            )
            .child(track_hit)
            .child(
                row().w(28.0).h(14.0).items_center().justify_end().inert().child(
                    text(format_music_time(duration_sec)).font(ts_lh(10.0, 600.0, 12.0)).color(pal.desc).font_features([(*b"tnum", 1u16)]),
                ),
            );
        exp_col = exp_col.child(bar_row);
    }

    // Row 3: control buttons. Equal 60pt side slots keep center 3 buttons dead-centered.
    let prev_btn = control_btn(
        "上一曲",
        el().size(20.0, 20.0).shape(m_skip_back_shape(pal.title, 20.0)).inert(),
        move |s: &mut AppState, tx: &mut Tx| {
            let act = if is_external { "external-prev" } else { "prev" };
            bridges::music_button_press(s, tx, is_desktop, act, None);
        },
    );
    let play_label = if playing { "暂停" } else { "播放" };
    let play_shape = if playing { m_pause_shape(pal.title) } else { m_play_shape(pal.title) };
    let play_btn = control_btn(
        play_label,
        el().size(22.0, 22.0).shape(play_shape).inert(),
        move |s: &mut AppState, tx: &mut Tx| {
            let act = if is_external { "external-play-pause" } else { "play-pause" };
            bridges::music_button_press(s, tx, is_desktop, act, None);
        },
    );
    let next_btn = control_btn(
        "下一曲",
        el().size(20.0, 20.0).shape(m_skip_fwd_shape(pal.title, 20.0)).inert(),
        move |s: &mut AppState, tx: &mut Tx| {
            let act = if is_external { "external-next" } else { "next" };
            bridges::music_button_press(s, tx, is_desktop, act, None);
        },
    );

    let center_group = row()
        .grow(1.0)
        .h(30.0)
        .items_center()
        .justify_center()
        .gap(26.0)
        .child(prev_btn)
        .child(play_btn)
        .child(next_btn);

    // Open player button (right, internal source only).
    let open_player_slot: El = if !is_external {
        let b = control_btn(
            "打开播放器",
            el().size(16.0, 16.0).shape(m_open_player_shape(pal.title, 16.0)).inert(),
            move |s: &mut AppState, tx: &mut Tx| {
                bridges::music_button_press(s, tx, is_desktop, "open-player", None);
            },
        );
        row().w(60.0).h(30.0).items_center().justify_end().pr(12.0).child(b)
    } else {
        row().w(60.0).h(30.0)
    };

    let (like_supported, is_liked) = bridges::like_info(s, is_external, is_desktop);
    let like_slot: El = if like_supported {
        let heart_col = if is_liked { hex(0xE53E3E) } else { pal.title };
        let h_shape = heart_shape(is_liked, heart_col, 16.0);
        let b = control_btn(
            if is_liked { "取消红心" } else { "红心" },
            el().size(16.0, 16.0).shape(h_shape).inert(),
            move |s: &mut AppState, tx: &mut Tx| {
                bridges::music_button_press(s, tx, is_desktop, "like", None);
            },
        );
        row().w(60.0).h(30.0).items_center().pl(12.0).child(b)
    } else {
        row().w(60.0).h(30.0)
    };

    let controls_row = row().w_full().h(30.0).items_center()
        .child(like_slot)
        .child(center_group)
        .child(open_player_slot);

    exp_col = exp_col.child(controls_row);

    let exp_layer_op = if expanded && hvr.expanded_text_visible { 1.0 } else { 0.0 };
    let mut exp_layer = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .opacity(exp_layer_op)
        .opacity_motion(Curve::tween(0.18, Easing::EASE_OUT))
        .frame_motion(Anim::INSTANT)
        .child(exp_col);
    if exp_layer_op <= 0.0 { exp_layer = exp_layer.inert(); }

    // Root relative container
    el()
        .key("nb-island-content-music")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .child(cover)
        .child(song_name)
        .child(wf)
        .child(exp_layer)
}

fn build_tunnel_content(it: &IslandItem, _hvr: &HvRender, pal: &Palette, fold_op: f32, exp_op: f32) -> El {
    let tunnel = it.tunnel.clone().unwrap_or(super::model::TunnelInfo {
        ip: String::new(), players: 0, role: "host".into(), stage: "working".into(), game: String::new(),
    });
    let ready = tunnel.stage == "ready";
    let dot_color = if ready { hex(0x22C55E) } else { hex(0xF59E0B) };
    let is_host = tunnel.role == "host";
    let title = if is_host {
        if ready { "房间已开启" } else { "正在创建房间…" }
    } else if ready {
        "已加入房间"
    } else {
        "正在加入房间…"
    };
    let fold_title = if is_host {
        if ready { "联机中" } else { "正在创建房间…" }
    } else if ready {
        "已加入"
    } else {
        "正在加入房间…"
    };

    // Fold row: icon + foldTitle + optional "N 人" pushed right (React pointerEvents: none).
    let mut fold_row = row()
        .pin(Some(0.0), Some(0.0), Some(0.0), None)
        .h(30.0)
        .pl(4.0)
        .pr(12.0)
        .items_center()
        .gap(8.0)
        .inert()
        .opacity(fold_op)
        .opacity_motion(Curve::tween(0.18, Easing::EASE_OUT))
        .frame_motion(Anim::INSTANT)
        .child(status_icon("info", Some("gamepad"), pal.accent, 22.0))
        .child(text(fold_title).font(ts_lh(11.5, 700.0, 14.0)).color(pal.title).shrink());
    if ready {
        fold_row = fold_row
            .child(el().grow(1.0).h(1.0))
            .child(text(format!("{} 人", tunnel.players)).font(ts_lh(11.5, 700.0, 14.0)).color(pal.title).font_features([(*b"tnum", 1u16)]));
    }

    // Expanded layer (padding 10px 16px, column justify-between; pointerEvents none except stop button).
    let mut top_line = row().w_full().items_center().gap(7.0).inert()
        .child(el().size(8.0, 8.0).radius(4.0).fill(dot_color))
        .child(text(title).font(ts(13.0, 700.0)).color(pal.title));
    if !tunnel.game.is_empty() {
        top_line = top_line
            .child(el().grow(1.0).h(1.0))
            .child(text(tunnel.game.clone()).font(ts(11.0, 600.0)).color(pal.desc).max_w(130.0).truncate());
    }

    let ip_block = col().w_full().inert()
        .child(text("IP 地址").font(ts_lh(10.5, 600.0, 14.0)).color(pal.desc).mb(1.0))
        .child(text(tunnel.ip.clone()).font(ts_lh(16.0, 700.0, 20.0)).color(pal.title).max_w(288.0).truncate());

    let players_group = row().items_baseline().gap(6.0).inert()
        .child(text("已连接玩家").font(ts_lh(10.5, 600.0, 14.0)).color(pal.desc))
        .child(text(format!("{}", tunnel.players)).font(ts_lh(15.0, 700.0, 20.0)).color(pal.title).font_features([(*b"tnum", 1u16)]))
        .child(text("人").font(ts_lh(10.5, 400.0, 14.0)).color(pal.desc));

    let stop_btn = row()
        .h(22.0)
        .px(9.0)
        .radius(999.0)
        .border(1.0, rgba(239, 68, 68, 0.4))
        .fill(rgba(239, 68, 68, 0.14))
        .center()
        .cursor(Cursor::Default)
        .help("停止联机".to_string())
        .on_press(|s: &mut AppState, tx: &mut Tx| {
            bridges::request_tunnel_stop(s);
            tx.wake_after(Duration::from_millis(16));
            crate::api::wake_ui();
        })
        .child(text("停止联机").font(ts_lh(10.5, 700.0, 20.0)).color(hex(0xEF4444)).inert());

    let bottom_row = row().w_full().items_center().justify_between().gap(8.0)
        .child(players_group)
        .child(stop_btn);

    let mut exp_layer = col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .py(10.0)
        .px(16.0)
        .justify_between()
        .opacity(exp_op)
        .opacity_motion(Curve::tween(0.18, Easing::EASE_OUT))
        .frame_motion(Anim::INSTANT)
        .child(top_line)
        .child(ip_block)
        .child(bottom_row);
    if exp_op <= 0.0 { exp_layer = exp_layer.inert(); }

    el()
        .key("nb-island-content-tunnel")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .child(fold_row)
        .child(exp_layer)
}

/* ------------------------------------------------------------------ */
/* Pill & host container                                                */
/* ------------------------------------------------------------------ */

struct Dims {
    w: f32,
    h: f32,
    radius: f32,
}

fn compute_dims(it: &IslandItem, hvr: &HvRender) -> Dims {
    let kind = it.kind.as_deref();
    let collapsed_w = match kind {
        Some("music") => MUSIC_COLLAPSED_WIDTH,
        Some("gameTunnel") => TUNNEL_COLLAPSED_WIDTH,
        _ => {
            let ct = shorten_message(non_empty(&it.title).or_else(|| non_empty(&it.description)).unwrap_or(""));
            let tw = measure_w(&ct, ts_lh(11.5, 600.0, 16.0)).min(120.0).max(0.0);
            56.0 + tw // icon wrapper 26 + spacer 12 + gap 8 + text + pr 10 = 56 + tw
        }
    };
    let expanded_h = match kind {
        Some("music") => MUSIC_EXPANDED_HEIGHT,
        Some("gameTunnel") => TUNNEL_EXPANDED_HEIGHT,
        _ => {
            if it.persistent {
                30.0
            } else if non_empty(&it.description).is_some() {
                62.0
            } else {
                34.0
            }
        }
    };

    let w = match hvr.phase {
        Phase::AppearCircle | Phase::ReplaceShrink | Phase::DismissShrink | Phase::DismissFade | Phase::Idle => 30.0,
        Phase::AppearGrow | Phase::ReplaceGrow => collapsed_w,
        Phase::Steady | Phase::Expanding | Phase::Collapsing => {
            if hvr.expanded_state { EXPANDED_WIDTH } else { collapsed_w }
        }
    };
    let h = match hvr.phase {
        Phase::Steady | Phase::Expanding | Phase::Collapsing if hvr.expanded_state => expanded_h,
        _ => 30.0,
    };
    let expanded_visual = hvr.expanded_state && matches!(hvr.phase, Phase::Steady | Phase::Expanding | Phase::Collapsing);
    let radius = if kind == Some("music") {
        22.0
    } else if expanded_visual {
        // 普通岛展开后内容占两行（标题 + 描述，高 62）时用纯胶囊圆角；单行展开保持 20（已等价于胶囊）。
        if kind != Some("gameTunnel") && h > 40.0 { 999.0 } else { 20.0 }
    } else {
        999.0
    };
    Dims { w, h, radius }
}

fn handle_hover(s: &mut AppState, tx: &mut Tx, is_desktop: bool, hovered: bool) {
    let Some(id) = store::current_id() else { return };
    if hovered {
        s.island_expanded = true;
        store::hold(s, &id);
        if is_desktop {
            crate::api::emit("island:cmd", serde_json::json!({ "op": "hold", "id": id, "_runeLocal": true }));
        }
    } else {
        if s.island_expanded { s.island_expanded = false; }
        store::extend(s, &id);
        if is_desktop {
            crate::api::emit("island:cmd", serde_json::json!({ "op": "extend", "id": id, "_runeLocal": true }));
        }
    }
    tx.wake_after(Duration::from_millis(30));
}

fn handle_pill_press(s: &mut AppState, tx: &mut Tx, is_desktop: bool) {
    let Some(it) = store::current_item_clone() else { return };

    if let Some(action) = it.click_action.clone() {
        if is_desktop {
            crate::api::emit("island:cmd", serde_json::json!({ "op": "click", "id": it.id.clone(), "shouldClose": false, "_runeLocal": true }));
        }
        store::run_click_action(s, tx, action);
        tx.wake_after(Duration::from_millis(30));
        return;
    }

    if s.island_expanded {
        s.island_expanded = false;
        store::extend(s, &it.id);
        if is_desktop {
            crate::api::emit("island:cmd", serde_json::json!({ "op": "click", "id": it.id, "shouldClose": false, "_runeLocal": true }));
        }
    } else if it.persistent {
        s.island_expanded = true;
        store::hold(s, &it.id);
        if is_desktop {
            crate::api::emit("island:cmd", serde_json::json!({ "op": "click", "id": it.id, "shouldClose": false, "_runeLocal": true }));
        }
    } else {
        if is_desktop {
            crate::api::emit("island:cmd", serde_json::json!({ "op": "click", "id": it.id.clone(), "shouldClose": true, "_runeLocal": true }));
        }
        store::close(s, tx, &it.id);
        s.island_expanded = false;
    }
    tx.wake_after(Duration::from_millis(16));
}

fn build_pill(s: &AppState, is_desktop: bool, hvr: &HvRender) -> El {
    let it = hvr.displayed.as_ref().expect("pill requires displayed item");
    let pal_dark = s.dark;
    let accent = s.accent;
    let pal = Palette {
        title: if pal_dark { hex(0xFFFFFF) } else { hex(0x1A1A1A) },
        desc: if pal_dark { rgba(255, 255, 255, 0.66) } else { rgba(0, 0, 0, 0.62) },
        bar_track: if pal_dark { rgba(255, 255, 255, 0.14) } else { rgba(0, 0, 0, 0.08) },
        accent,
    };

    // Glass settings: embedded only (`!IS_ISLAND_WINDOW && liquidGlassEnabled && islandLiquidGlassEnabled`).
    let glass_on = !is_desktop && s.glass_on && bridges::island_liquid_glass_setting();
    let glass_mode = bridges::island_glass_mode_setting();
    let glass_real = glass_on && glass_mode != "frosted";

    let bg = if glass_real {
        if pal_dark { rgba(12, 12, 12, 0.22) } else { rgba(255, 255, 255, 0.10) }
    } else if glass_on {
        if pal_dark { rgba(24, 24, 26, 0.55) } else { rgba(255, 255, 255, 0.52) }
    } else {
        // Opaque pillBg: desktop window is always opaque; embedded non-glass uses 0.96/0.95 alpha.
        if is_desktop {
            if pal_dark { hex(0x141414) } else { hex(0xFFFFFF) }
        } else if pal_dark {
            rgba(20, 20, 20, 0.95)
        } else {
            rgba(255, 255, 255, 0.96)
        }
    };
    let pill_border = if pal_dark { rgba(255, 255, 255, 0.12) } else { rgba(0, 0, 0, 0.08) };

    let dims = compute_dims(it, hvr);
    // 出现时不做 scale 缩放（scale 恒为 1.0），只由 w/h 从初始圆同步膨胀展开成胶囊，避免“先放大再展开”两段分离；
    // 结束保持圈缩小：先 DismissShrink 缩成圆（scale 1.0），再 DismissFade 把圆缩小到 0 消失。
    let pill_scale: f32 = match hvr.phase {
        Phase::DismissFade => 0.0,
        _ => 1.0,
    };
    let scale_anim: Anim = match hvr.phase {
        Phase::AppearGrow => Spring::new(0.3, 0.2).into(),
        Phase::DismissFade => Curve::tween(0.2, Easing::EASE_IN).into(),
        _ => Curve::tween(0.18, Easing::EASE_OUT).into(),
    };
    let fold_op = if hvr.fold_visible { 1.0 } else { 0.0 };
    let exp_op = if hvr.expanded_text_visible { 1.0 } else { 0.0 };

    let mut surface = el()
        .key(if is_desktop { "nb-island-pill-desktop" } else { "nb-island-pill-embed" })
        .w(dims.w)
        .h(dims.h)
        .radius(dims.radius)
        .fill(bg)
        .border(1.0, pill_border);

    if glass_real {
        surface = surface.backdrop_blur(BackdropBlur::new(2.0).saturate(1.35));
        surface = glass::glass_inset_shadows(surface, pal_dark);
    } else if glass_on {
        surface = surface.backdrop_blur(BackdropBlur::new(10.0).saturate(1.4));
        surface = glass::glass_inset_shadows(surface, pal_dark);
    }

    let mut content = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .radius(dims.radius)
        .clip_rounded(dims.radius);

    match it.kind.as_deref() {
        Some("music") => {
            content = content.child(build_music_content(s, is_desktop, hvr, &pal, fold_op, exp_op));
        }
        Some("gameTunnel") if it.tunnel.is_some() => {
            content = content.child(build_tunnel_content(it, hvr, &pal, fold_op, exp_op));
        }
        _ => {
            content = content.child(build_normal_content(it, hvr, dims.w, dims.h, &pal));
        }
    }

    let rect_live = if is_desktop { desktop_ctl::desktop_pill_rect_live() } else { desktop_ctl::embed_pill_rect_live() };

    // 只让宽高（布局 frame）走 PILL_SPRING 弹簧，不让圆角（RADIUS）参与弹簧插值。
    // 原因（Rune 源码 commit/apply.rs 验证）：`.motion(...)` 同时驱动 frame 与 RADIUS，
    // 导致 999（胶囊哨兵值）与 22/20 在低阻尼弹簧下来回超调振荡，圆角一直变。
    // `.frame_motion(...)` 只驱动宽高，圆角瞬时切换，与 React `borderRadius` 普通样式一致。
    let frame_anim: Anim = PILL_SPRING.into();
    surface = surface
        .frame_motion(frame_anim)
        .transition(Transition::none())
        .drawn_rect_into(&rect_live)
        .child(content)
        .cursor(Cursor::Default)
        .on_hover_change(move |s: &mut AppState, hovered: bool, tx: &mut Tx| {
            handle_hover(s, tx, is_desktop, hovered);
        })
        .on_press(move |s: &mut AppState, tx: &mut Tx| {
            handle_pill_press(s, tx, is_desktop);
        });

    // 全程保持不透明：出现靠圈放大、消失靠圈缩小到 0（不做透明度淡入淡出，不触发玻璃模糊丢失）。
    surface = surface
        .scale(pill_scale)
        .scale_motion(scale_anim)
        .opacity(1.0);
    if hvr.phase == Phase::DismissFade {
        surface = surface.inert();
    }

    if is_desktop {
        surface = surface
            .on_pressing_change(|_s: &mut AppState, pressing: bool, _tx: &mut Tx| {
                desktop_ctl::on_desktop_pressing_change(pressing);
            });
    }

    let remote_mode = store::is_remote_mode();
    let hidden_by_remote = remote_mode && !is_desktop;
    let waiting_music_data =
        (it.kind.as_deref() == Some("music") && s.pages.music.music.current_song.is_none() && bridges::ext_title(s).is_none())
        || (it.kind.as_deref() == Some("gameTunnel") && it.tunnel.is_none());
    let hidden_visual = hidden_by_remote || waiting_music_data;
    if hidden_visual {
        surface = surface.opacity(0.0).inert();
    }
    surface
}

fn build_overlay(s: &AppState, is_desktop: bool, hvr: &HvRender) -> El {
    let pill = build_pill(s, is_desktop, hvr);
    row()
        .key(if is_desktop { "nb-island-overlay-desktop" } else { "nb-island-overlay-embed" })
        .pin(Some(0.0), Some(4.0), Some(0.0), None)
        .justify_center()
        .items_start()
        .raise()
        // 只禁用新挂载时的默认入场淡入（防止出现时半透明淡入），但保留内部 frame_motion 宽高弹簧。
        // 注意不要用 `.instant_changes()`：它会把子树的 `frame_motion` 布局弹簧也压成瞬时落定。
        .instant_entrances()
        .transition(Transition::none())
        .child(pill)
}

/// Pure view builder: reads the phase-machine snapshot advanced by `poll_hosts`, never mutates it.
pub fn host_view(s: &AppState, _cx: &mut Cx<AppState>) -> Option<El> {
    if store::is_remote_mode() { return None; }
    let hvr = HV_EMBED.with(|c| snapshot_hv(&c.borrow()));
    if hvr.displayed.is_none() || hvr.phase == Phase::Idle { return None; }
    Some(build_overlay(s, false, &hvr))
}

/// Pure view builder for the desktop window: reads snapshot advanced by `desktop_island_poll`.
pub fn desktop_overlay(s: &AppState, _cx: &mut Cx<AppState>) -> Option<El> {
    let hvr = HV_DESKTOP.with(|c| snapshot_hv(&c.borrow()));
    if hvr.displayed.is_none() || hvr.phase == Phase::Idle { return None; }
    Some(build_overlay(s, true, &hvr))
}
