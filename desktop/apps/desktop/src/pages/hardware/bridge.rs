//! Shared async bridge, toast queue, and formatting helpers for the hardware/driver page group.
//! Used only by modules owned by the Hardware group (pages/hardware, nvidia_*, bsod_log, app_manager, comp/hardware_card).

use std::future::Future;
use std::sync::{LazyLock, Mutex};

use serde_json::{json, Value};

use crate::state::AppState;

static TOAST_QUEUE: LazyLock<Mutex<Vec<(String, String)>>> = LazyLock::new(|| Mutex::new(Vec::new()));

/// Push a toast message onto the cross-thread queue (safe from background tokio threads).
pub fn push_toast(kind: &str, msg: impl Into<String>) {
    if let Ok(mut q) = TOAST_QUEUE.lock() {
        q.push((kind.to_string(), msg.into()));
    }
    crate::api::wake_ui();
}

/// Drain queued background toasts into `s.toast`. Called from every Hardware-group page `poll`
/// so queued toasts are delivered immediately by whichever of our pages is active.
pub fn drain_toasts(s: &mut AppState) -> bool {
    let items: Vec<(String, String)> = match TOAST_QUEUE.lock() {
        Ok(mut q) => {
            if q.is_empty() {
                return false;
            }
            std::mem::take(&mut *q)
        }
        Err(_) => return false,
    };
    for (kind, msg) in items {
        s.toast(&kind, msg);
    }
    true
}

/// Spawn a background future on the tokio runtime (with UI runtime guard context installed).
pub fn spawn_async<F>(fut: F)
where
    F: Future<Output = ()> + Send + 'static,
{
    nexbox_lib::host::enter_tokio_runtime();
    tokio::spawn(fut);
}

pub fn is_store_build(s: &AppState) -> bool {
    s.ctx.store_build()
}

/// Fixed-point formatting matching JS `toFixed` on exact binary floating-point values.
pub fn to_fixed(v: f64, digits: usize) -> String {
    if !v.is_finite() {
        return if v.is_nan() { "NaN".to_string() } else { v.to_string() };
    }
    format!("{:.*}", digits.min(100), v)
}

/// Exact port of `src/lib/format-size.ts` (`formatSize` for byte counts).
pub fn format_size_bytes(bytes: f64) -> String {
    if bytes == 0.0 {
        return "0 B".to_string();
    }
    if bytes < 1024.0 {
        if bytes.fract() == 0.0 {
            return format!("{}", bytes as i64);
        }
        return format!("{}", bytes);
    }
    if bytes < 1024.0 * 1024.0 {
        return format!("{} KB", to_fixed(bytes / 1024.0, 1));
    }
    if bytes < 1024.0 * 1024.0 * 1024.0 {
        return format!("{} MB", to_fixed(bytes / (1024.0 * 1024.0), 1));
    }
    format!("{} GB", to_fixed(bytes / (1024.0 * 1024.0 * 1024.0), 2))
}

/// `formatRate(bps)` used by `PerformancePanel` and `ProcessDetailPanel`.
pub fn format_rate(bps: f64) -> String {
    if bps == 0.0 {
        "0".to_string()
    } else {
        format!("{}/s", format_size_bytes(bps))
    }
}

/// Format non-negative decimal with comma thousands separators and fixed fraction digits
/// (matches JS `toLocaleString("en-US", { minimumFractionDigits: n, maximumFractionDigits: n })`).
pub fn to_fixed_commas(v: f64, digits: usize) -> String {
    let s = to_fixed(v.abs(), digits);
    let neg = v < 0.0;
    let (int_part, frac_part) = match s.split_once('.') {
        Some((a, b)) => (a, Some(b)),
        None => (s.as_str(), None),
    };
    let mut out = String::new();
    if neg {
        out.push('-');
    }
    let chars: Vec<char> = int_part.chars().collect();
    let len = chars.len();
    for (i, c) in chars.iter().enumerate() {
        if i > 0 && (len - i) % 3 == 0 {
            out.push(',');
        }
        out.push(*c);
    }
    if let Some(f) = frac_part {
        out.push('.');
        out.push_str(f);
    }
    out
}

pub fn spin_angle(now: f64) -> f32 {
    let period = 0.6f64; // Chakra default speed is 0.45s..0.8s; 0.6s is smooth and calm
    let t = ((now % period) + period) % period;
    (t / period) as f32 * std::f32::consts::TAU
}

pub fn spinner_size(name: &str) -> f32 {
    match name {
        "xs" => 12.0,
        "sm" => 16.0,
        "lg" => 32.0,
        "xl" => 48.0,
        _ => 24.0,
    }
}

/// Open an `http(s)` URL in the system default browser (`open_system_browser` backend command).
pub fn open_url(url: &str) {
    crate::api::call_bg("open_system_browser", json!({ "url": url }));
}

/// Open a URL in the system browser and surface a toast on failure (mirrors React `shell.open` try/catch).
pub fn open_url_checked(url: String, err_title: String) {
    spawn_async(async move {
        if let Err(e) = crate::api::call("open_system_browser", json!({ "url": url })).await {
            push_toast("error", format!("{}：{}", err_title, e));
        }
    });
}

pub fn value_to_json_string(v: &Value, key: &str) -> String {
    v.get(key).and_then(|x| x.as_str()).unwrap_or("").to_string()
}
