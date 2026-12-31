use rand::RngCore;
use serde_json::Value;

const REDACT_KEYS: &[&str] = &[
    "cookie",
    "token",
    "password",
    "secret",
    "authorization",
    "access_token",
    "refresh_token",
];

const ARGS_REDACT_KEYS: &[&str] = &[
    "cookie",
    "token",
    "password",
    "secret",
    "authorization",
    "access_token",
    "refresh_token",
    "invite_text",
    "pairing_code",
    "pairingcode",
];

pub(crate) fn gen_token() -> String {
    let mut bytes = [0u8; 32];
    rand::rngs::OsRng.fill_bytes(&mut bytes);
    use base64::Engine;
    format!("nbx_mcp_{}", base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(bytes))
}

pub(crate) fn const_eq(a: &str, b: &str) -> bool {
    let ab = a.as_bytes();
    let bb = b.as_bytes();
    if ab.len() != bb.len() {
        return false;
    }
    let mut diff: u8 = 0;
    for i in 0..ab.len() {
        diff |= ab[i] ^ bb[i];
    }
    diff == 0
}

pub(crate) fn now_ms() -> u64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

pub(crate) fn local_hms() -> String {
    chrono::Local::now().format("%H:%M:%S").to_string()
}

pub(crate) fn truncate_chars(s: &str, max_chars: usize) -> String {
    if s.chars().count() <= max_chars {
        return s.to_string();
    }
    let mut out: String = s.chars().take(max_chars).collect();
    out.push_str("…");
    out
}

pub(crate) fn redact_for_resource(v: &mut Value) {
    match v {
        Value::Object(map) => {
            map.retain(|k, _| {
                let lk = k.to_ascii_lowercase();
                !REDACT_KEYS.contains(&lk.as_str()) && lk != "pairing_code" && lk != "pairingcode"
            });
            for (_, val) in map.iter_mut() {
                redact_for_resource(val);
            }
        }
        Value::Array(arr) => {
            for item in arr.iter_mut() {
                redact_for_resource(item);
            }
        }
        _ => {}
    }
}

fn redact_args_values(v: &mut Value) {
    match v {
        Value::Object(map) => {
            for (k, val) in map.iter_mut() {
                let lk = k.to_ascii_lowercase();
                if ARGS_REDACT_KEYS.contains(&lk.as_str()) {
                    *val = Value::String("***".to_string());
                } else {
                    redact_args_values(val);
                }
            }
        }
        Value::Array(arr) => {
            for item in arr.iter_mut() {
                redact_args_values(item);
            }
        }
        _ => {}
    }
}

pub(crate) fn redact_args_summary(args: &Value, max_chars: usize) -> String {
    let mut cloned = args.clone();
    redact_args_values(&mut cloned);
    let compact = serde_json::to_string(&cloned).unwrap_or_else(|_| "{}".to_string());
    truncate_chars(&compact, max_chars)
}
