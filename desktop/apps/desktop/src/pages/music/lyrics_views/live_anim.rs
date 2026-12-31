//! Shared `Live` handles and background animation driver for player styles.
//! Continuous spin, glow breathing and ripple transforms update bound layers directly
//! on a producer thread (`Live::set` wakes the window coalesced and skips unchanged bits),
//! so idle/playing animations never rebuild the app `view()`.

use std::f32::consts::TAU;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Once, OnceLock};
use std::time::{Duration, Instant};

use rune::Live;

use super::immersive::cubic_bezier;

const MAX_RIPPLES: usize = 24;
const SIDE_SLOTS: usize = 12;
const VINYL_PERIOD_SEC: f64 = 24.0;

static MUSIC_PLAYING: AtomicBool = AtomicBool::new(false);
static VINYL_MOUNTED: AtomicBool = AtomicBool::new(false);
static DISC_MOUNTED: AtomicBool = AtomicBool::new(false);
static RIPPLE_MOUNTED: AtomicBool = AtomicBool::new(false);
static RIPPLE_MAX_DIM_BITS: AtomicU32 = AtomicU32::new(0);

pub fn set_music_playing(v: bool) {
    MUSIC_PLAYING.store(v, Ordering::Relaxed);
}

pub fn set_vinyl_mounted(v: bool) {
    VINYL_MOUNTED.store(v, Ordering::Relaxed);
    ensure_started();
}

pub fn set_disc_mounted(v: bool) {
    DISC_MOUNTED.store(v, Ordering::Relaxed);
    ensure_started();
}

pub fn set_ripple_mounted(v: bool) {
    RIPPLE_MOUNTED.store(v, Ordering::Relaxed);
    ensure_started();
}

pub fn set_ripple_max_dim(d: f32) {
    if d.is_finite() && d > 0.0 {
        RIPPLE_MAX_DIM_BITS.store(d.to_bits(), Ordering::Relaxed);
    }
}

pub fn vinyl_angle_live() -> &'static Live<f32> {
    static S: OnceLock<Live<f32>> = OnceLock::new();
    S.get_or_init(|| Live::new(0.0f32))
}

pub fn vinyl_glow_scale_live() -> &'static Live<f32> {
    static S: OnceLock<Live<f32>> = OnceLock::new();
    S.get_or_init(|| Live::new(1.0f32))
}

pub fn vinyl_glow_op_live() -> &'static Live<f32> {
    static S: OnceLock<Live<f32>> = OnceLock::new();
    S.get_or_init(|| Live::new(1.0f32))
}

pub fn disc_angle_live() -> &'static Live<f32> {
    static S: OnceLock<Live<f32>> = OnceLock::new();
    S.get_or_init(|| Live::new(0.0f32))
}

struct RippleLives {
    scale: Vec<Live<f32>>,
    op: Vec<Live<f32>>,
}

fn ripple_lives() -> &'static RippleLives {
    static L: OnceLock<RippleLives> = OnceLock::new();
    L.get_or_init(|| RippleLives {
        scale: (0..MAX_RIPPLES).map(|_| Live::new(0.0f32)).collect(),
        op: (0..MAX_RIPPLES).map(|_| Live::new(0.0f32)).collect(),
    })
}

pub fn ripple_scale_live(i: usize) -> &'static Live<f32> {
    &ripple_lives().scale[i.min(MAX_RIPPLES - 1)]
}

pub fn ripple_op_live(i: usize) -> &'static Live<f32> {
    &ripple_lives().op[i.min(MAX_RIPPLES - 1)]
}

struct RippleItem {
    slot: usize,
    size_factor: f32,
    duration: f64,
    delay: f64,
    spawn_clock: f64,
}

struct RippleSim {
    ripples: Vec<RippleItem>,
    next_spawn_at: f64,
    initialized: bool,
    first: bool,
    rng: u64,
    next_left: usize,
    next_right: usize,
}

impl RippleSim {
    fn new() -> Self {
        Self {
            ripples: Vec::new(),
            next_spawn_at: 0.0,
            initialized: false,
            first: true,
            rng: 0x123456789abcdef0,
            next_left: 0,
            next_right: SIDE_SLOTS,
        }
    }

    fn rand01(&mut self) -> f32 {
        let mut x = self.rng;
        x ^= x << 13;
        x ^= x >> 7;
        x ^= x << 17;
        self.rng = x;
        ((x >> 40) as f32) / ((1u64 << 24) as f32)
    }

    fn step(&mut self, now: f64) {
        if !self.initialized {
            self.initialized = true;
            self.next_spawn_at = now;
            self.first = true;
        }

        self.ripples.retain(|r| now - r.spawn_clock < r.delay + r.duration);

        let mut guard = 0;
        while now >= self.next_spawn_at && guard < 8 {
            guard += 1;
            let wave = 0.5 + 0.5 * ((now * 1000.0 / 640.0).sin());
            let intensity: f64 = if self.first {
                0.95
            } else {
                let r = self.rand01() as f64;
                (wave * 0.72 + r * 0.34).clamp(0.15, 1.0)
            };
            self.first = false;

            for &left in &[true, false] {
                let r_size = self.rand01() as f64;
                let r_dur = self.rand01() as f64;
                let r_delay = self.rand01() as f64;
                let size_factor = (0.62 + intensity * 0.3 + r_size * 0.15) as f32;
                let duration = 3.6 + r_dur * 1.6;
                let delay = r_delay * 0.4;
                let slot = if left {
                    let s = self.next_left;
                    self.next_left = (self.next_left + 1) % SIDE_SLOTS;
                    s
                } else {
                    let s = self.next_right;
                    self.next_right = if self.next_right >= MAX_RIPPLES - 1 { SIDE_SLOTS } else { self.next_right + 1 };
                    s
                };
                self.ripples.push(RippleItem {
                    slot,
                    size_factor,
                    duration,
                    delay,
                    spawn_clock: self.next_spawn_at,
                });
            }

            self.next_spawn_at += (1080.0 - intensity * 580.0) / 1000.0;
        }

        if self.ripples.len() > MAX_RIPPLES {
            let drop_n = self.ripples.len() - MAX_RIPPLES;
            self.ripples.drain(0..drop_n);
        }
    }
}

fn ripple_opacity_keyframes(p: f64) -> f32 {
    const KF: &[(f64, f64)] = &[(0.0, 0.0), (0.10, 1.0), (0.60, 0.92), (0.85, 0.38), (1.0, 0.0)];
    let p = p.clamp(0.0, 1.0);
    for w in KF.windows(2) {
        let (p0, v0) = w[0];
        let (p1, v1) = w[1];
        if p <= p1 {
            let local = if p1 > p0 { (p - p0) / (p1 - p0) } else { 1.0 };
            let eased = cubic_bezier(0.25, 0.6, 0.4, 1.0, local);
            return (v0 + (v1 - v0) * eased) as f32;
        }
    }
    0.0
}

pub fn ensure_started() {
    static START: Once = Once::new();
    START.call_once(|| {
        let _ = std::thread::Builder::new()
            .name("nexbox-music-live-anim".into())
            .spawn(|| {
                let start = Instant::now();
                let mut last_now = start.elapsed().as_secs_f64();
                let mut vinyl_accum = 0.0f64;
                let mut vinyl_breath_clock = 0.0f64;
                let mut disc_angle = 0.0f64;
                let mut sim = RippleSim::new();
                let mut prev_ripple_on = false;

                loop {
                    let loop_start = Instant::now();
                    let now_sec = loop_start.duration_since(start).as_secs_f64();
                    let dt = (now_sec - last_now).clamp(0.0, 0.1);
                    last_now = now_sec;

                    let playing = MUSIC_PLAYING.load(Ordering::Relaxed);
                    let vinyl_on = VINYL_MOUNTED.load(Ordering::Relaxed);
                    let disc_on = DISC_MOUNTED.load(Ordering::Relaxed);
                    let ripple_on = RIPPLE_MOUNTED.load(Ordering::Relaxed);

                    if vinyl_on {
                        if playing {
                            vinyl_accum += dt;
                            vinyl_breath_clock += dt;
                        }
                        let angle = ((vinyl_accum % VINYL_PERIOD_SEC) / VINYL_PERIOD_SEC * TAU as f64) as f32;
                        vinyl_angle_live().set(angle);

                        let (glow_scale, glow_op) = if playing {
                            let phase = (vinyl_breath_clock / 5.0).rem_euclid(1.0);
                            let tri = if phase < 0.5 { phase * 2.0 } else { (1.0 - phase) * 2.0 };
                            let ease = (tri * tri * (3.0 - 2.0 * tri)) as f32;
                            (1.0 + 0.06 * ease, 0.85 + 0.15 * ease)
                        } else {
                            (1.0, 1.0)
                        };
                        vinyl_glow_scale_live().set(glow_scale);
                        vinyl_glow_op_live().set(glow_op);
                    }

                    if disc_on {
                        if playing {
                            disc_angle = (disc_angle + dt * TAU as f64 / 12.0) % TAU as f64;
                        }
                        disc_angle_live().set(disc_angle as f32);
                    }

                    if ripple_on {
                        if !prev_ripple_on {
                            sim = RippleSim::new();
                        }
                        let max_dim = f32::from_bits(RIPPLE_MAX_DIM_BITS.load(Ordering::Relaxed));
                        let box_d = if max_dim > 1.0 { max_dim.max(200.0) } else { 1000.0 };
                        let mut scales = [0.0f32; MAX_RIPPLES];
                        let mut ops = [0.0f32; MAX_RIPPLES];
                        sim.step(now_sec);
                        for r in &sim.ripples {
                            let local_t = now_sec - r.spawn_clock - r.delay;
                            if local_t < 0.0 || r.duration <= 0.0 {
                                continue;
                            }
                            let p = (local_t / r.duration).min(1.0);
                            if p >= 1.0 {
                                continue;
                            }
                            let scale_u = cubic_bezier(0.25, 0.6, 0.4, 1.0, p) as f32;
                            let scale_k = 0.3 + 0.7 * scale_u;
                            let op = ripple_opacity_keyframes(p);
                            if op <= 0.001 {
                                continue;
                            }
                            let size_px = (max_dim.max(1.0) * r.size_factor).max(200.0);
                            let radius = (size_px * 0.5 * scale_k).max(1.0);
                            scales[r.slot] = radius / (box_d * 0.5);
                            ops[r.slot] = op;
                        }
                        for i in 0..MAX_RIPPLES {
                            ripple_scale_live(i).set(scales[i]);
                            ripple_op_live(i).set(ops[i]);
                        }
                    } else if prev_ripple_on {
                        for i in 0..MAX_RIPPLES {
                            ripple_scale_live(i).set(0.0);
                            ripple_op_live(i).set(0.0);
                        }
                    }
                    prev_ripple_on = ripple_on;

                    let active = vinyl_on || disc_on || ripple_on;
                    let budget = if active { Duration::from_millis(16) } else { Duration::from_millis(120) };
                    let spent = loop_start.elapsed();
                    if spent < budget {
                        std::thread::sleep(budget - spent);
                    }
                }
            });
    });
}
