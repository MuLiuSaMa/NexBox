//! 自适应多网卡调度器。
//!
//! 新连接按平滑加权轮询（SWRR）选卡，支持最大速度优先、按权重、自适应吞吐、
//! 弹性吞吐与低延迟优先五种调度策略；连接失败进入指数冷却，成功一次即恢复；
//! 已建立连接不会被迁移。

use crate::nic_aggregation::adapters::{AdapterView, Binding};
use crate::nic_aggregation::config::{
    normalize_strategy, AggConfig, STRATEGY_ADAPTIVE_THROUGHPUT, STRATEGY_ELASTIC_THROUGHPUT,
    STRATEGY_LATENCY_FIRST, STRATEGY_MAXIMUM_SPEED, STRATEGY_WEIGHTED,
};
use serde::{Deserialize, Serialize};
use std::collections::HashSet;
use std::net::IpAddr;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const ADAPTIVE_MIN_SPEED_BPS: f64 = 32.0 * 1024.0;
const ELASTIC_MIN_SPEED_BPS: f64 = 16.0 * 1024.0;
const COOLDOWN_BASE_SECS: u64 = 5;
const COOLDOWN_MAX_SECS: u64 = 60;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Strategy {
    MaximumSpeed,
    Weighted,
    AdaptiveThroughput,
    ElasticThroughput,
    LatencyFirst,
}

impl Strategy {
    pub fn parse(value: &str) -> Self {
        match normalize_strategy(value).as_str() {
            STRATEGY_WEIGHTED => Self::Weighted,
            STRATEGY_ADAPTIVE_THROUGHPUT => Self::AdaptiveThroughput,
            STRATEGY_ELASTIC_THROUGHPUT => Self::ElasticThroughput,
            STRATEGY_LATENCY_FIRST => Self::LatencyFirst,
            _ => Self::MaximumSpeed,
        }
    }

    pub fn id(self) -> &'static str {
        match self {
            Self::MaximumSpeed => STRATEGY_MAXIMUM_SPEED,
            Self::Weighted => STRATEGY_WEIGHTED,
            Self::AdaptiveThroughput => STRATEGY_ADAPTIVE_THROUGHPUT,
            Self::ElasticThroughput => STRATEGY_ELASTIC_THROUGHPUT,
            Self::LatencyFirst => STRATEGY_LATENCY_FIRST,
        }
    }
}

#[derive(Default, Debug)]
pub struct AdapterCounters {
    pub active: AtomicU64,
    pub bytes_up: AtomicU64,
    pub bytes_down: AtomicU64,
}

/// 连接/流占用的网卡租约；drop 时减少该卡活动连接数。
pub struct AdapterLease {
    pub guid: String,
    pub name: String,
    counters: Arc<AdapterCounters>,
}

impl AdapterLease {
    pub fn add_up(&self, bytes: usize) {
        self.counters.bytes_up.fetch_add(bytes as u64, Ordering::Relaxed);
    }

    pub fn add_down(&self, bytes: usize) {
        self.counters.bytes_down.fetch_add(bytes as u64, Ordering::Relaxed);
    }
}

impl Drop for AdapterLease {
    fn drop(&mut self) {
        let _ = self.counters.active.fetch_sub(1, Ordering::Relaxed);
    }
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct RuntimeAdapter {
    pub guid: String,
    pub name: String,
    pub kind: String,
    pub ipv4: String,
    pub ipv6: String,
    pub state: String,
    pub configured_weight: u32,
    pub effective_weight: f64,
    pub share_pct: f64,
    pub active_connections: u64,
    pub up_rate: f64,
    pub down_rate: f64,
    pub up_total: u64,
    pub down_total: u64,
    pub latency_ms: f64,
    pub cooldown_remaining_ms: u64,
    pub consecutive_failures: u32,
}

struct Entry {
    binding: Binding,
    configured_weight: u32,
    effective_weight: f64,
    current: i64,
    health_ewma: f64,
    latency_ewma_ms: f64,
    speed_ewma_bps: f64,
    consecutive_failures: u32,
    cooldown_until: Option<Instant>,
    offline: bool,
    counters: Arc<AdapterCounters>,
    prev_up: u64,
    prev_down: u64,
    prev_sample_at: Instant,
    up_rate: f64,
    down_rate: f64,
}

struct Inner {
    entries: Vec<Entry>,
    last_tick: Instant,
}

pub struct Scheduler {
    inner: Mutex<Inner>,
    strategy: Strategy,
}

fn placeholder_binding(guid: &str) -> Binding {
    Binding {
        guid: guid.to_string(),
        name: guid.to_string(),
        kind: "other".to_string(),
        if_index: 0,
        ipv6_if_index: 0,
        source_v4: None,
        source_v6: None,
        dns_v4: Vec::new(),
        dns_v6: Vec::new(),
        usable: false,
        link_speed_mbps: 0,
    }
}

fn weight_units(effective_weight: f64) -> i64 {
    (effective_weight * 100.0).round().max(10.0) as i64
}

impl Scheduler {
    pub fn new(config: &AggConfig, views: &[AdapterView], now: Instant) -> Self {
        let mut entries = Vec::with_capacity(config.selected.len());
        for pref in &config.selected {
            let guid = pref.guid.trim().to_ascii_uppercase();
            let view = views.iter().find(|v| v.guid.eq_ignore_ascii_case(&guid));
            let (binding, offline) = match view {
                Some(v) if v.up && v.usable => (v.to_binding(), false),
                Some(v) => {
                    let mut b = v.to_binding();
                    b.usable = false;
                    (b, true)
                }
                None => (placeholder_binding(&guid), true),
            };
            entries.push(Entry {
                binding,
                configured_weight: pref.weight.clamp(1, 100) as u32,
                effective_weight: pref.weight.clamp(1, 100) as f64,
                current: 0,
                health_ewma: 1.0,
                latency_ewma_ms: 0.0,
                speed_ewma_bps: 0.0,
                consecutive_failures: 0,
                cooldown_until: None,
                offline,
                counters: Arc::new(AdapterCounters::default()),
                prev_up: 0,
                prev_down: 0,
                prev_sample_at: now,
                up_rate: 0.0,
                down_rate: 0.0,
            });
        }
        let scheduler = Self {
            inner: Mutex::new(Inner { entries, last_tick: now }),
            strategy: Strategy::parse(&config.strategy),
        };
        if let Ok(mut guard) = scheduler.inner.lock() {
            scheduler.recompute_locked(&mut guard, now);
        }
        scheduler
    }

    pub fn strategy(&self) -> Strategy {
        self.strategy
    }

    fn recompute_locked(&self, inner: &mut Inner, now: Instant) {
        let max_speed = inner
            .entries
            .iter()
            .filter(|e| !e.offline && e.binding.usable)
            .map(|e| e.speed_ewma_bps)
            .fold(0.0_f64, f64::max);
        let min_latency = inner
            .entries
            .iter()
            .filter(|e| {
                !e.offline
                    && e.binding.usable
                    && !e.cooldown_until.is_some_and(|t| now < t)
                    && e.latency_ewma_ms > 0.0
            })
            .map(|e| e.latency_ewma_ms)
            .fold(f64::INFINITY, f64::min);

        let mut total_units: i64 = 0;
        for entry in inner.entries.iter_mut() {
            let available = !entry.offline && entry.binding.usable;
            let cooling = entry.cooldown_until.is_some_and(|t| now < t);
            if !available || cooling {
                entry.effective_weight = 0.0;
                entry.current = 0;
                continue;
            }
            let health = entry.health_ewma.clamp(0.2, 1.0);
            let raw = match self.strategy {
                Strategy::MaximumSpeed => health,
                Strategy::Weighted => entry.configured_weight as f64 * health,
                Strategy::AdaptiveThroughput | Strategy::ElasticThroughput => {
                    let elastic = self.strategy == Strategy::ElasticThroughput;
                    let floor = if elastic { 0.05 } else { 0.2 };
                    let threshold = if elastic {
                        ELASTIC_MIN_SPEED_BPS
                    } else {
                        ADAPTIVE_MIN_SPEED_BPS
                    };
                    let share = if max_speed < threshold {
                        1.0
                    } else if entry.speed_ewma_bps <= 0.0 {
                        floor
                    } else {
                        (floor + (1.0 - floor) * (entry.speed_ewma_bps / max_speed)).clamp(floor, 1.0)
                    };
                    health * share
                }
                Strategy::LatencyFirst => {
                    let latency_factor = if entry.latency_ewma_ms <= 0.0 {
                        0.75
                    } else if min_latency.is_finite() {
                        (0.25 + 0.75 * (min_latency / entry.latency_ewma_ms).clamp(0.1, 1.0))
                            .clamp(0.25, 1.0)
                    } else {
                        1.0
                    };
                    health * latency_factor
                }
            };
            entry.effective_weight = raw.max(0.1);
            total_units += weight_units(entry.effective_weight);
        }
        if total_units > 0 {
            for entry in inner.entries.iter_mut() {
                if entry.effective_weight > 0.0 {
                    entry.current = entry.current.clamp(-total_units, total_units);
                }
            }
        }
    }

    /// 选一张可用网卡并推进 SWRR；`excluded` 为本次请求已失败过的 GUID。
    pub fn pick(&self, now: Instant, excluded: &HashSet<String>, require: Option<IpAddr>) -> Option<Binding> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        self.recompute_locked(&mut inner, now);

        let mut total_units: i64 = 0;
        let mut best_idx: Option<usize> = None;
        let mut best_current = i64::MIN;
        let mut best_guid = String::new();
        for (idx, entry) in inner.entries.iter_mut().enumerate() {
            let cooling = entry.cooldown_until.is_some_and(|t| now < t);
            if entry.offline
                || !entry.binding.usable
                || cooling
                || entry.effective_weight <= 0.0
                || excluded.iter().any(|g| g.eq_ignore_ascii_case(&entry.binding.guid))
            {
                continue;
            }
            if let Some(ip) = require {
                if !entry.binding.supports(ip) {
                    continue;
                }
            }
            let w = weight_units(entry.effective_weight);
            entry.current += w;
            total_units += w;
            let replace = best_idx.is_none()
                || entry.current > best_current
                || (entry.current == best_current && entry.binding.guid < best_guid);
            if replace {
                best_idx = Some(idx);
                best_current = entry.current;
                best_guid = entry.binding.guid.clone();
            }
        }
        let idx = best_idx?;
        let chosen = &mut inner.entries[idx];
        chosen.current -= total_units;
        Some(chosen.binding.clone())
    }

    pub fn refresh(&self, views: &[AdapterView], now: Instant) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        for entry in inner.entries.iter_mut() {
            let view = views.iter().find(|v| v.guid.eq_ignore_ascii_case(&entry.binding.guid));
            match view {
                Some(v) if v.up && v.usable => {
                    let new_binding = v.to_binding();
                    let changed = entry.offline
                        || entry.binding.source_v4 != new_binding.source_v4
                        || entry.binding.source_v6 != new_binding.source_v6
                        || entry.binding.if_index != new_binding.if_index
                        || entry.binding.ipv6_if_index != new_binding.ipv6_if_index;
                    let was_offline = entry.offline;
                    entry.binding = new_binding;
                    entry.offline = false;
                    if changed {
                        entry.speed_ewma_bps = 0.0;
                        entry.up_rate = 0.0;
                        entry.down_rate = 0.0;
                        entry.prev_up = entry.counters.bytes_up.load(Ordering::Relaxed);
                        entry.prev_down = entry.counters.bytes_down.load(Ordering::Relaxed);
                        entry.prev_sample_at = now;
                    }
                    if was_offline {
                        entry.consecutive_failures = 0;
                        entry.cooldown_until = None;
                    }
                }
                Some(v) => {
                    let mut b = v.to_binding();
                    b.usable = false;
                    entry.binding = b;
                    entry.offline = true;
                    entry.effective_weight = 0.0;
                    entry.current = 0;
                }
                None => {
                    entry.binding.usable = false;
                    entry.offline = true;
                    entry.effective_weight = 0.0;
                    entry.current = 0;
                }
            }
        }
        self.recompute_locked(&mut inner, now);
    }

    pub fn tick(&self, now: Instant) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let elapsed = now.saturating_duration_since(inner.last_tick).as_secs_f64();
        if elapsed > 0.0 {
            inner.last_tick = now;
        }
        for entry in inner.entries.iter_mut() {
            let up = entry.counters.bytes_up.load(Ordering::Relaxed);
            let down = entry.counters.bytes_down.load(Ordering::Relaxed);
            let delta_up = up.saturating_sub(entry.prev_up);
            let delta_down = down.saturating_sub(entry.prev_down);
            let dt = now.saturating_duration_since(entry.prev_sample_at).as_secs_f64();
            let sample_dt = if dt > 0.0 { dt.min(5.0) } else { 1.0 };
            entry.up_rate = delta_up as f64 / sample_dt;
            entry.down_rate = delta_down as f64 / sample_dt;
            let (alpha, decay) = if self.strategy == Strategy::ElasticThroughput {
                (0.55, 0.35)
            } else {
                (0.3, 0.5)
            };
            if entry.offline || entry.cooldown_until.is_some_and(|t| now < t) {
                entry.speed_ewma_bps *= decay;
            } else if delta_down > 0 {
                entry.speed_ewma_bps =
                    (1.0 - alpha) * entry.speed_ewma_bps + alpha * (delta_down as f64 / sample_dt);
            } else {
                entry.speed_ewma_bps *= decay;
            }
            entry.prev_up = up;
            entry.prev_down = down;
            entry.prev_sample_at = now;
        }
        self.recompute_locked(&mut inner, now);
    }

    pub fn record_success(&self, guid: &str, rtt_ms: f64, now: Instant) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = inner.entries.iter_mut().find(|e| e.binding.guid.eq_ignore_ascii_case(guid)) {
            entry.consecutive_failures = 0;
            entry.cooldown_until = None;
            entry.health_ewma = (0.8 * entry.health_ewma + 0.2).clamp(0.2, 1.0);
            if rtt_ms.is_finite() && rtt_ms >= 0.0 {
                entry.latency_ewma_ms = if entry.latency_ewma_ms <= 0.0 {
                    rtt_ms
                } else {
                    0.8 * entry.latency_ewma_ms + 0.2 * rtt_ms
                };
            }
        }
        self.recompute_locked(&mut inner, now);
    }

    pub fn record_failure(&self, guid: &str, _is_timeout: bool, now: Instant) {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(entry) = inner.entries.iter_mut().find(|e| e.binding.guid.eq_ignore_ascii_case(guid)) {
            entry.consecutive_failures = entry.consecutive_failures.saturating_add(1);
            entry.health_ewma = (entry.health_ewma * 0.7).max(0.2);
            let exp = (entry.consecutive_failures.saturating_sub(1)).min(4);
            let secs = (COOLDOWN_BASE_SECS << exp).min(COOLDOWN_MAX_SECS);
            entry.cooldown_until = Some(now + Duration::from_secs(secs));
        }
        self.recompute_locked(&mut inner, now);
    }

    pub fn acquire_lease(&self, guid: &str) -> Option<AdapterLease> {
        let inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        let entry = inner
            .entries
            .iter()
            .find(|e| e.binding.guid.eq_ignore_ascii_case(guid))?;
        entry.counters.active.fetch_add(1, Ordering::Relaxed);
        Some(AdapterLease {
            guid: entry.binding.guid.clone(),
            name: entry.binding.name.clone(),
            counters: entry.counters.clone(),
        })
    }

    pub fn snapshot(&self, now: Instant) -> Vec<RuntimeAdapter> {
        let mut inner = self.inner.lock().unwrap_or_else(|e| e.into_inner());
        self.recompute_locked(&mut inner, now);
        let total_effective: f64 = inner
            .entries
            .iter()
            .filter(|e| e.effective_weight > 0.0)
            .map(|e| e.effective_weight)
            .sum();
        inner
            .entries
            .iter()
            .map(|entry| {
                let cooling = entry.cooldown_until.is_some_and(|t| now < t);
                let state = if entry.offline {
                    "offline"
                } else if cooling {
                    "cooldown"
                } else {
                    "active"
                };
                RuntimeAdapter {
                    guid: entry.binding.guid.clone(),
                    name: entry.binding.name.clone(),
                    kind: entry.binding.kind.clone(),
                    ipv4: entry.binding.source_v4.map(|v| v.to_string()).unwrap_or_default(),
                    ipv6: entry.binding.source_v6.map(|v| v.to_string()).unwrap_or_default(),
                    state: state.to_string(),
                    configured_weight: entry.configured_weight,
                    effective_weight: (entry.effective_weight * 100.0).round() / 100.0,
                    share_pct: if total_effective > 0.0 {
                        (entry.effective_weight / total_effective * 1000.0).round() / 10.0
                    } else {
                        0.0
                    },
                    active_connections: entry.counters.active.load(Ordering::Relaxed),
                    up_rate: entry.up_rate.round(),
                    down_rate: entry.down_rate.round(),
                    up_total: entry.counters.bytes_up.load(Ordering::Relaxed),
                    down_total: entry.counters.bytes_down.load(Ordering::Relaxed),
                    latency_ms: (entry.latency_ewma_ms * 10.0).round() / 10.0,
                    cooldown_remaining_ms: entry
                        .cooldown_until
                        .map(|t| t.saturating_duration_since(now).as_millis() as u64)
                        .unwrap_or(0),
                    consecutive_failures: entry.consecutive_failures,
                }
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::nic_aggregation::config::AdapterPref;
    use std::collections::HashMap;

    fn view(guid: &str, ip: &str) -> AdapterView {
        AdapterView {
            guid: guid.to_string(),
            name: format!("NIC-{guid}"),
            kind: "ethernet".into(),
            if_index: 1,
            ipv4: vec![ip.to_string()],
            up: true,
            usable: true,
            ..Default::default()
        }
    }

    fn cfg(weights: &[(&str, u8)], strategy: &str) -> AggConfig {
        AggConfig {
            selected: weights
                .iter()
                .map(|(g, w)| AdapterPref { guid: g.to_string(), weight: *w })
                .collect(),
            mode: "system_proxy".into(),
            strategy: strategy.to_string(),
            takeover_system_proxy: false,
        }
    }

    fn count_picks(s: &Scheduler, now: Instant, n: usize) -> HashMap<String, usize> {
        let excluded = HashSet::new();
        let mut counts = HashMap::new();
        for _ in 0..n {
            let b = s.pick(now, &excluded, None).expect("must pick");
            *counts.entry(b.guid).or_insert(0) += 1;
        }
        counts
    }

    #[test]
    fn swrr_matches_configured_weights() {
        let now = Instant::now();
        let views = vec![view("{A}", "10.0.0.2"), view("{B}", "10.0.1.2"), view("{C}", "10.0.2.2")];
        let s = Scheduler::new(&cfg(&[("{A}", 25), ("{B}", 50), ("{C}", 25)], STRATEGY_WEIGHTED), &views, now);
        let c = count_picks(&s, now, 400);
        assert_eq!(c.get("{A}").copied(), Some(100));
        assert_eq!(c.get("{B}").copied(), Some(200));
        assert_eq!(c.get("{C}").copied(), Some(100));
    }

    #[test]
    fn failure_cools_down_and_recovers() {
        let now = Instant::now();
        let views = vec![view("{A}", "10.0.0.2"), view("{B}", "10.0.1.2")];
        let s = Scheduler::new(&cfg(&[("{A}", 50), ("{B}", 50)], STRATEGY_WEIGHTED), &views, now);
        s.record_failure("{A}", true, now);
        for i in 0..20 {
            let b = s.pick(now + Duration::from_millis(i * 50), &HashSet::new(), None).unwrap();
            assert_eq!(b.guid, "{B}");
        }
        let snap = s.snapshot(now + Duration::from_secs(1));
        let a = snap.iter().find(|x| x.guid == "{A}").unwrap();
        assert_eq!(a.state, "cooldown");
        assert!(a.cooldown_remaining_ms > 0);
        // 5 秒冷却结束后重新参与
        let later = now + Duration::from_secs(6);
        s.record_success("{A}", 10.0, later);
        let c = count_picks(&s, later, 100);
        let a_count = c.get("{A}").copied().unwrap_or(0);
        assert!((40..=46).contains(&a_count), "恢复后 A 应重新获得接近一半的调度份额，实际 {c:?}");
        assert_eq!(c.get("{A}").copied().unwrap_or(0) + c.get("{B}").copied().unwrap_or(0), 100);
    }

    #[test]
    fn adaptive_prefers_faster_adapter() {
        let now = Instant::now();
        let views = vec![view("{A}", "10.0.0.2"), view("{B}", "10.0.1.2")];
        let s = Scheduler::new(&cfg(&[("{A}", 50), ("{B}", 50)], STRATEGY_ADAPTIVE_THROUGHPUT), &views, now);
        let la = s.acquire_lease("{A}").unwrap();
        let lb = s.acquire_lease("{B}").unwrap();
        la.add_down(100_000);
        lb.add_down(1_000_000);
        drop(la);
        drop(lb);
        let t1 = now + Duration::from_secs(1);
        s.tick(t1);
        // 让 EWMA 达到稳定：继续按相同速率注入若干秒
        for i in 2..=6 {
            let la = s.acquire_lease("{A}").unwrap();
            let lb = s.acquire_lease("{B}").unwrap();
            la.add_down(100_000);
            lb.add_down(1_000_000);
            drop(la);
            drop(lb);
            s.tick(now + Duration::from_secs(i));
        }
        let t = now + Duration::from_secs(6);
        let counts = count_picks(&s, t, 200);
        assert!(counts["{B}"] > counts["{A}"] * 2, "adaptive counts: {counts:?}");
    }

    #[test]
    fn refresh_marks_offline_and_back() {
        let now = Instant::now();
        let views = vec![view("{A}", "10.0.0.2"), view("{B}", "10.0.1.2")];
        let s = Scheduler::new(&cfg(&[("{A}", 50), ("{B}", 50)], STRATEGY_ADAPTIVE_THROUGHPUT), &views, now);
        s.refresh(&views[..1], now);
        let snap = s.snapshot(now);
        assert_eq!(snap.iter().find(|x| x.guid == "{B}").unwrap().state, "offline");
        let b = s.pick(now, &HashSet::new(), None).unwrap();
        assert_eq!(b.guid, "{A}");
        s.refresh(&views, now + Duration::from_secs(1));
        let snap = s.snapshot(now + Duration::from_secs(1));
        assert_eq!(snap.iter().find(|x| x.guid == "{B}").unwrap().state, "active");
    }

    #[test]
    fn literal_family_filter_skips_v4_only_adapter_for_v6() {
        let now = Instant::now();
        let views = vec![view("{A}", "10.0.0.2"), view("{B}", "10.0.1.2")];
        let s = Scheduler::new(&cfg(&[("{A}", 50), ("{B}", 50)], STRATEGY_MAXIMUM_SPEED), &views, now);
        let v6: IpAddr = "2408::1".parse().unwrap();
        assert!(s.pick(now, &HashSet::new(), Some(v6)).is_none());
    }

    #[test]
    fn maximum_speed_ignores_weights_for_equal_links() {
        let now = Instant::now();
        let views = vec![view("{A}", "10.0.0.2"), view("{B}", "10.0.1.2")];
        let s = Scheduler::new(&cfg(&[("{A}", 25), ("{B}", 75)], STRATEGY_MAXIMUM_SPEED), &views, now);
        let c = count_picks(&s, now, 200);
        assert_eq!(c.get("{A}").copied(), Some(100));
        assert_eq!(c.get("{B}").copied(), Some(100));
    }

    #[test]
    fn latency_first_prefers_lower_rtt_adapter() {
        let now = Instant::now();
        let views = vec![view("{A}", "10.0.0.2"), view("{B}", "10.0.1.2")];
        let s = Scheduler::new(&cfg(&[("{A}", 50), ("{B}", 50)], STRATEGY_LATENCY_FIRST), &views, now);
        s.record_success("{A}", 12.0, now);
        s.record_success("{B}", 96.0, now);
        let c = count_picks(&s, now, 200);
        assert!(
            c["{A}"] > c["{B}"] * 2,
            "低延迟网卡应获得明显更高份额：{c:?}"
        );
    }

    #[test]
    fn elastic_throughput_prefers_faster_adapter() {
        let now = Instant::now();
        let views = vec![view("{A}", "10.0.0.2"), view("{B}", "10.0.1.2")];
        let s = Scheduler::new(
            &cfg(&[("{A}", 50), ("{B}", 50)], STRATEGY_ELASTIC_THROUGHPUT),
            &views,
            now,
        );
        for i in 0..5 {
            let la = s.acquire_lease("{A}").unwrap();
            let lb = s.acquire_lease("{B}").unwrap();
            la.add_down(100_000);
            lb.add_down(1_000_000);
            drop(la);
            drop(lb);
            s.tick(now + Duration::from_secs(i + 1));
        }
        let t = now + Duration::from_secs(5);
        let counts = count_picks(&s, t, 200);
        assert!(
            counts["{B}"] > counts["{A}"] * 3,
            "elastic counts: {counts:?}"
        );
    }
}
