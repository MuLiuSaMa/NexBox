//! Frame pacing / per-frame CPU cost tracing for the main window.
//!
//! * Always on: logs the display refresh rate once Rune reports it, and again whenever it changes
//!   (the window dragged onto another monitor), so frame pacing can be checked against the panel.
//! * `NEXBOX_FRAME_TRACE=1`: appends one summary line per 60 drawn frames to the app log with the
//!   gap between consecutive drawn frames (min / p50 / p95 / max), Rune's CPU `update_ms`
//!   (events, poll, view, layout) and `encode_ms` (prepare, draw, compositor), the paint pass
//!   count, the pacing codes Rune admitted those frames with, and which pollers asked for the
//!   "heavy" frames (update ≥ 2.5 ms). Gaps restart after an idle (undrawn) frame, so the numbers
//!   describe continuous motion only.
//! * `NEXBOX_FRAME_TRACE=2`: additionally logs one line per heavy frame with its poller sources.
//!
//! Meant for release builds: `dev-fast` compiles the app crates at `opt-level = 0`.

use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::Instant;

use rune::{FrameEncoded, FrameOutcome};

/// Drawn frames aggregated per log line.
const BUCKET: u32 = 60;

/// A drawn frame whose runtime update took at least this long counts as "heavy".
const HEAVY_UPDATE_MS: f64 = 2.5;

/// Wire names of Rune's `FramePacingCode` variants, in discriminant order.
const PACING_NAMES: [&str; 12] = [
    "unknown",
    "tick",
    "rested_now",
    "urgent_now",
    "slot_retry",
    "quiet_unclaimed",
    "unpaced_auth",
    "unpaced_deferred",
    "skip_stale",
    "skip_submit_gap",
    "skip_target_gap",
    "skip_drain",
];

/// Pollers that can ask for a redraw, as bits or-ed into the frame's source mask
/// ([`note_source`]). Names follow in [`SOURCE_NAMES`].
pub mod src {
    pub const EVENTS: u32 = 1 << 0;
    pub const ROUTE: u32 = 1 << 1;
    pub const MUSIC: u32 = 1 << 2;
    pub const LYRICS: u32 = 1 << 3;
    pub const SHELL_BG: u32 = 1 << 4;
    pub const SHELL_SIDEBAR: u32 = 1 << 5;
    pub const SHELL_SWITCH: u32 = 1 << 6;
    pub const SHELL_OTHER: u32 = 1 << 7;
    pub const ISLAND: u32 = 1 << 8;
    pub const OTHER: u32 = 1 << 9;
    pub const NONE: u32 = 1 << 10;
}

const SOURCE_NAMES: [&str; 11] = [
    "events",
    "route",
    "music",
    "lyrics",
    "bg",
    "sidebar",
    "switch",
    "shell",
    "island",
    "other",
    "none",
];

/// CPU stages (`App::on_frame_stage`) summed over the bucket's heavy frames. Durations are
/// inclusive: `runtime` contains `commit`, which contains `view` / `layout` / `text`.
const STAGE_NAMES: [&str; 20] = [
    "redraw",
    "acquire",
    "runtime",
    "view",
    "commit",
    "layout",
    "text",
    "glyph_atlas",
    "paint",
    "apply",
    "upload",
    "encode",
    "submit",
    "present",
    "input",
    "motion",
    "poll",
    "damage",
    "occlude",
    "layers",
];

fn stage_index(stage: &rune::FrameStage) -> Option<usize> {
    use rune::FrameStage::*;
    Some(match stage {
        Redraw => 0,
        Acquire => 1,
        Runtime => 2,
        View => 3,
        Commit => 4,
        Layout => 5,
        Text => 6,
        GlyphAtlas => 7,
        Paint => 8,
        Apply => 9,
        Upload => 10,
        Encode => 11,
        Submit => 12,
        Present => 13,
        Input => 14,
        Motion => 15,
        Poll => 16,
        Damage => 17,
        Occlude => 18,
        Layers => 19,
        _ => return None,
    })
}

/// Whether `NEXBOX_FRAME_TRACE` is set (also gates the `on_frame_stage` hook registration).
pub fn requested() -> bool {
    enabled()
}

/// `App::on_frame_stage` hook: inclusive wall time per CPU stage of the frame in progress.
pub fn on_frame_stage(e: &rune::FrameStageEvent) {
    if !enabled() || e.seq().is_none() {
        return;
    }
    let Some(idx) = stage_index(&e.stage()) else { return };
    let mut t = TRACE.lock().unwrap_or_else(|e| e.into_inner());
    match e.boundary() {
        rune::StageBoundary::Begin => {
            if t.stage_depth[idx] == 0 {
                t.stage_begin[idx] = Some(Instant::now());
            }
            t.stage_depth[idx] += 1;
        }
        _ => {
            t.stage_depth[idx] = t.stage_depth[idx].saturating_sub(1);
            if t.stage_depth[idx] == 0 {
                if let Some(b) = t.stage_begin[idx].take() {
                    t.stage_ms[idx] += b.elapsed().as_secs_f64() * 1000.0;
                }
            }
        }
    }
}

static SOURCES: AtomicU32 = AtomicU32::new(0);
static VERBOSE: AtomicBool = AtomicBool::new(false);

/// Records that the poller `bit` (one of [`src`]) asked for a redraw while building the current
/// frame. No-op unless `NEXBOX_FRAME_TRACE` is set.
#[inline]
pub fn note_source(bit: u32) {
    if enabled() {
        SOURCES.fetch_or(bit, Ordering::Relaxed);
    }
}

fn enabled() -> bool {
    static ON: OnceLock<bool> = OnceLock::new();
    *ON.get_or_init(|| {
        let level = std::env::var("NEXBOX_FRAME_TRACE").unwrap_or_default();
        VERBOSE.store(level.trim() == "2", Ordering::Relaxed);
        !level.trim().is_empty()
    })
}

struct Trace {
    last_refresh: Option<f64>,
    /// `Instant` of the previous drawn main-window frame; `None` across idle gaps.
    last_at: Option<Instant>,
    n: u32,
    heavy: u32,
    gaps: Vec<f64>,
    update: Vec<f64>,
    encode: Vec<f64>,
    passes: Vec<f64>,
    unchanged: u32,
    skipped: u32,
    pacing: [u32; PACING_NAMES.len()],
    /// Per-source count over the bucket's heavy frames.
    heavy_src: [u32; SOURCE_NAMES.len()],
    /// Per-source count over all poller-attributed frames (light and heavy).
    any_src: [u32; SOURCE_NAMES.len()],
    /// Rate limit for the per-frame verbose lines.
    verbose_last: Option<Instant>,
    verbose_count: u32,
    /// Stage timing of the frame in progress (see [`on_frame_stage`]).
    stage_begin: [Option<Instant>; STAGE_NAMES.len()],
    stage_depth: [u32; STAGE_NAMES.len()],
    stage_ms: [f64; STAGE_NAMES.len()],
    /// Stage totals over the bucket's heavy frames.
    heavy_stage_ms: [f64; STAGE_NAMES.len()],
    /// Rune cache counters over the bucket's drawn frames: retained nodes reused / freshly painted
    /// by paint-keep, and memo rebuilds.
    paint_hits: f64,
    paint_misses: f64,
    memo_misses: f64,
}

impl Trace {
    const fn new() -> Self {
        Self {
            last_refresh: None,
            last_at: None,
            n: 0,
            heavy: 0,
            gaps: Vec::new(),
            update: Vec::new(),
            encode: Vec::new(),
            passes: Vec::new(),
            unchanged: 0,
            skipped: 0,
            pacing: [0; PACING_NAMES.len()],
            heavy_src: [0; SOURCE_NAMES.len()],
            any_src: [0; SOURCE_NAMES.len()],
            verbose_last: None,
            verbose_count: 0,
            stage_begin: [None; STAGE_NAMES.len()],
            stage_depth: [0; STAGE_NAMES.len()],
            stage_ms: [0.0; STAGE_NAMES.len()],
            heavy_stage_ms: [0.0; STAGE_NAMES.len()],
            paint_hits: 0.0,
            paint_misses: 0.0,
            memo_misses: 0.0,
        }
    }

    fn reset_bucket(&mut self) {
        self.n = 0;
        self.heavy = 0;
        self.gaps.clear();
        self.update.clear();
        self.encode.clear();
        self.passes.clear();
        self.unchanged = 0;
        self.skipped = 0;
        self.pacing = [0; PACING_NAMES.len()];
        self.heavy_src = [0; SOURCE_NAMES.len()];
        self.any_src = [0; SOURCE_NAMES.len()];
        self.heavy_stage_ms = [0.0; STAGE_NAMES.len()];
        self.paint_hits = 0.0;
        self.paint_misses = 0.0;
        self.memo_misses = 0.0;
    }

    /// Folds the finished frame's stage times into the heavy totals and clears them.
    fn finish_frame_stages(&mut self, heavy: bool) {
        if heavy {
            for (acc, v) in self.heavy_stage_ms.iter_mut().zip(self.stage_ms.iter()) {
                *acc += *v;
            }
        }
        self.stage_ms = [0.0; STAGE_NAMES.len()];
        self.stage_begin = [None; STAGE_NAMES.len()];
        self.stage_depth = [0; STAGE_NAMES.len()];
    }
}

static TRACE: Mutex<Trace> = Mutex::new(Trace::new());

fn quantile(sorted: &[f64], q: usize) -> f64 {
    if sorted.is_empty() {
        0.0
    } else {
        sorted[(sorted.len() * q / 100).min(sorted.len() - 1)]
    }
}

/// `(avg, p50, p95)` in place over `v` (sorted).
fn stats(v: &mut [f64]) -> (f64, f64, f64) {
    v.sort_by(|a, b| a.partial_cmp(b).unwrap_or(std::cmp::Ordering::Equal));
    if v.is_empty() {
        (0.0, 0.0, 0.0)
    } else {
        (v.iter().sum::<f64>() / v.len() as f64, quantile(v, 50), quantile(v, 95))
    }
}

fn sources(mask: u32) -> String {
    let mut out = Vec::new();
    for (i, name) in SOURCE_NAMES.iter().enumerate() {
        if mask & (1 << i) != 0 {
            out.push(*name);
        }
    }
    if out.is_empty() {
        "-".to_string()
    } else {
        out.join("+")
    }
}

fn histogram(counts: &[u32; SOURCE_NAMES.len()]) -> String {
    let out: Vec<String> = SOURCE_NAMES
        .iter()
        .zip(counts.iter())
        .filter(|(_, c)| **c > 0)
        .map(|(name, c)| format!("{name}={c}"))
        .collect();
    if out.is_empty() {
        "-".to_string()
    } else {
        out.join(" ")
    }
}

/// `App::on_frame_encoded` hook for the main window.
pub fn on_frame_encoded(e: &FrameEncoded) {
    let mut t = TRACE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(hz) = e.refresh_hz() {
        if t.last_refresh.is_none_or(|prev| (prev - hz).abs() > 0.5) {
            log::info!("[Rune] display refresh: {hz:.2} Hz");
            t.last_refresh = Some(hz);
        }
    }
    if !enabled() {
        return;
    }
    let mask = SOURCES.swap(0, Ordering::Relaxed);
    let is_main = e.window().is_none_or(|w| w == "main");
    if !is_main {
        return;
    }
    match e.outcome() {
        FrameOutcome::Drawn => {
            let now = Instant::now();
            if let Some(prev) = t.last_at {
                t.gaps.push(now.duration_since(prev).as_secs_f64() * 1000.0);
            }
            t.last_at = Some(now);
            let update = e.update_ms().unwrap_or(0.0);
            let encode = e.encode_ms().unwrap_or(0.0);
            t.update.push(update);
            t.encode.push(encode);
            t.passes.push(f64::from(e.paint_passes()));
            let caches = e.cache_counts();
            if let Some(c) = caches {
                t.paint_hits += f64::from(c.paint_hits);
                t.paint_misses += f64::from(c.paint_misses);
                t.memo_misses += f64::from(c.memo_misses);
            }
            let code = e.pacing_code().as_u8() as usize;
            if code < t.pacing.len() {
                t.pacing[code] += 1;
            }
            let heavy = update >= HEAVY_UPDATE_MS;
            if heavy {
                t.heavy += 1;
                for (i, c) in t.heavy_src.iter_mut().enumerate() {
                    if mask & (1 << i) != 0 {
                        *c += 1;
                    }
                }
                if mask == 0 {
                    t.heavy_src[SOURCE_NAMES.len() - 1] += 1;
                }
            }
            if mask != 0 {
                for (i, c) in t.any_src.iter_mut().enumerate() {
                    if mask & (1 << i) != 0 {
                        *c += 1;
                    }
                }
            }
            if heavy && VERBOSE.load(Ordering::Relaxed) {
                // At most 40 verbose lines per second.
                let due = t.verbose_last.is_none_or(|prev| now.duration_since(prev).as_secs() >= 1);
                if due {
                    t.verbose_last = Some(now);
                    t.verbose_count = 0;
                }
                if t.verbose_count < 40 {
                    t.verbose_count += 1;
                    let caches = caches.map_or("-".to_string(), |c| {
                        format!("paint_keep={}/{} memo_miss={}", c.paint_hits, c.paint_misses, c.memo_misses)
                    });
                    log::info!(
                        "[frame-heavy] update={update:.2}ms encode={encode:.2}ms passes={} sources={} stages_ms {} caches {caches}",
                        e.paint_passes(),
                        sources(mask),
                        {
                            // Inclusive per-stage ms of this very frame.
                            let mut parts: Vec<String> = Vec::new();
                            for (i, name) in STAGE_NAMES.iter().enumerate() {
                                let ms = t.stage_ms[i];
                                if ms > 0.05 && !matches!(*name, "redraw" | "runtime" | "commit") {
                                    parts.push(format!("{name}={ms:.2}"));
                                }
                            }
                            parts.join(" ")
                        },
                    );
                }
            }
            t.n += 1;
            t.finish_frame_stages(heavy);
        }
        FrameOutcome::Unchanged => {
            t.unchanged += 1;
            t.last_at = None;
            t.finish_frame_stages(false);
        }
        _ => {
            t.skipped += 1;
            t.last_at = None;
            t.finish_frame_stages(false);
        }
    }
    if t.n < BUCKET {
        return;
    }

    let mut gaps = std::mem::take(&mut t.gaps);
    let mut update = std::mem::take(&mut t.update);
    let mut encode = std::mem::take(&mut t.encode);
    let mut passes = std::mem::take(&mut t.passes);
    let (g_avg, g_p50, g_p95) = stats(&mut gaps);
    let g_min = gaps.first().copied().unwrap_or(0.0);
    let g_max = gaps.last().copied().unwrap_or(0.0);
    let (u_avg, _, u_p95) = stats(&mut update);
    let (e_avg, _, e_p95) = stats(&mut encode);
    let (p_avg, _, _) = stats(&mut passes);
    let pacing = PACING_NAMES
        .iter()
        .zip(t.pacing.iter())
        .filter(|(_, c)| **c > 0)
        .map(|(name, c)| format!("{name}={c}"))
        .collect::<Vec<_>>()
        .join(" ");
    // Inclusive ms per heavy frame; `runtime` ⊇ `commit` ⊇ `view`/`layout`/`text`.
    let stages = STAGE_NAMES
        .iter()
        .zip(t.heavy_stage_ms.iter())
        .filter(|(_, v)| **v > 0.0)
        .map(|(name, v)| format!("{name}={:.2}", *v / t.heavy.max(1) as f64))
        .collect::<Vec<_>>()
        .join(" ");
    log::info!(
        "[frame-trace] drawn={} heavy={} unchanged={} skipped={} refresh={}Hz | gap_ms avg={g_avg:.2} min={g_min:.2} p50={g_p50:.2} p95={g_p95:.2} max={g_max:.2} | update_ms avg={u_avg:.2} p95={u_p95:.2} | encode_ms avg={e_avg:.2} p95={e_p95:.2} | paint_passes avg={p_avg:.1} | pacing {pacing} | heavy_src {} | any_src {} | heavy_stages_ms {}",
        t.n,
        t.heavy,
        t.unchanged,
        t.skipped,
        t.last_refresh.map_or("?".to_string(), |hz| format!("{hz:.2}")),
        histogram(&t.heavy_src),
        histogram(&t.any_src),
        if stages.is_empty() { "-".to_string() } else { stages },
    );
    log::info!(
        "[frame-trace] paint_keep hits/frame={:.0} misses/frame={:.0} | memo_misses/frame={:.2}",
        t.paint_hits / t.n.max(1) as f64,
        t.paint_misses / t.n.max(1) as f64,
        t.memo_misses / t.n.max(1) as f64,
    );
    t.reset_bucket();
}
