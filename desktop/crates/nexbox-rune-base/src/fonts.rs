//! Bundled font registration (MiSans VF default; other fonts lazy-loaded to save RAM).
//!
//! Fonts are no longer embedded into the DLL: they ship as `fonts/*.woff2` beside the exe
//! (`scripts/build-rune-thin.ps1` stages them; dev runs fall back to the repo's `public/fonts/`).
//! Keeping ~19 MB of woff2 out of `.rdata` makes the app DLL smaller and updates cheaper.

use std::collections::HashMap;
use std::sync::{LazyLock, Mutex, Once, OnceLock};

pub const MI_SANS_FAMILY: &str = "MiSans VF";
pub const SANS_FAMILY_LIST: &str = "MiSans VF, \"Microsoft YaHei\", system-ui, sans-serif";
pub const MONO_FAMILY_LIST: &str = "Consolas, \"Cascadia Mono\", monospace";

static MI_SANS: Once = Once::new();
static SINTER: Once = Once::new();
static AI_DIAN: Once = Once::new();
static CUBIC: Once = Once::new();
static NOTO_SERIF: Once = Once::new();

/// Loads a bundled font from `fonts/<name>` beside the exe (or the repo's `public/fonts/` in dev).
/// The bytes are leaked once so they satisfy `rune::text::add_static_font`'s `&'static [u8]`.
pub fn bundled_font_bytes(name: &str) -> Option<&'static [u8]> {
    static CACHE: OnceLock<Mutex<HashMap<String, Option<&'static [u8]>>>> = OnceLock::new();
    let cache = CACHE.get_or_init(|| Mutex::new(HashMap::new()));
    if let Ok(map) = cache.lock() {
        if let Some(v) = map.get(name) {
            return *v;
        }
    }
    let loaded = load_bundled_font(name);
    if let Ok(mut map) = cache.lock() {
        map.insert(name.to_string(), loaded);
    }
    loaded
}

fn load_bundled_font(name: &str) -> Option<&'static [u8]> {
    let mut candidates: Vec<std::path::PathBuf> = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            candidates.push(dir.join("fonts").join(name));
        }
    }
    // Dev fallback (`cargo run` / dev-fast): exe is under target/<profile>, fonts live in public/.
    candidates.push(
        std::path::PathBuf::from(env!("CARGO_MANIFEST_DIR"))
            .join("..")
            .join("..")
            .join("..")
            .join("public")
            .join("fonts")
            .join(name),
    );
    for path in candidates {
        match std::fs::read(&path) {
            Ok(bytes) => {
                let leaked: &'static [u8] = Box::leak(bytes.into_boxed_slice());
                return Some(leaked);
            }
            Err(_) => continue,
        }
    }
    log::warn!("[Fonts] 找不到字体文件 {name}（应位于 exe 同目录 fonts/）");
    None
}

/// `add_static_font` 零拷贝持有 `&'static [u8]`：优先取未压缩的 SFNT（.ttf/.otf），
/// 这样只永久驻留一份 SFNT 字节；若取 woff2，压缩包与解压后的 SFNT 会同时驻留（多占一份）。
fn bundled_font_best(sfnt: &str, woff2: &str) -> Option<&'static [u8]> {
    bundled_font_bytes(sfnt).or_else(|| bundled_font_bytes(woff2))
}

pub fn register_startup_fonts() {
    MI_SANS.call_once(|| {
        // 直接传原始 MiSansVF.ttf（19.16MB）给 add_static_font：Rune 零拷贝持有同一份 SFNT，
        // 相比加载 woff2（永久泄漏 11.36MB 压缩包 + 解压 19.16MB TTF = 30.5MB）省 11.36MB，且省去启动解压。
        if let Some(bytes) = bundled_font_best("MiSansVF.ttf", "MiSansVF.woff2") {
            let fams = rune::text::add_static_font(bytes);
            log::info!("[Fonts] MiSans registered as {:?}", fams);
        }
    });
}

/// Key names matching `src/index.css` `@font-face` font-family values.
pub fn ensure_font(key: &str) {
    match key {
        "MiSans" | "MiSans VF" => register_startup_fonts(),
        "Sinter-Regular" => {
            SINTER.call_once(|| {
                if let Some(bytes) = bundled_font_best("Sinter-Regular.otf", "Sinter-Regular.woff2") {
                    let _ = rune::text::add_static_font(bytes);
                }
            });
        }
        "AiDianFengYaHei" => {
            AI_DIAN.call_once(|| {
                if let Some(bytes) = bundled_font_best("AiDianFengYaHei.ttf", "AiDianFengYaHei.woff2") {
                    let _ = rune::text::add_static_font(bytes);
                }
            });
        }
        "Cubic" => {
            CUBIC.call_once(|| {
                if let Some(bytes) = bundled_font_best("Cubic.ttf", "Cubic.woff2") {
                    let _ = rune::text::add_static_font(bytes);
                }
            });
        }
        "NotoSerifSC-900" => {
            NOTO_SERIF.call_once(|| {
                if let Some(bytes) = bundled_font_bytes("NotoSerifSC-900.woff2") {
                    let _ = rune::text::add_static_font(bytes);
                }
            });
        }
        _ => {}
    }
}

pub fn register_font_bytes(tx: &mut rune::Tx, bytes: Vec<u8>) -> Vec<String> {
    tx.add_font(bytes)
}

use base64::Engine;

static CSS_LIST_CACHE: LazyLock<Mutex<HashMap<String, String>>> =
    LazyLock::new(|| Mutex::new(HashMap::new()));

fn css_list_from_names(names: Vec<String>, fallback_name: &str) -> String {
    let list: Vec<String> = if names.is_empty() {
        vec![fallback_name.to_string()]
    } else {
        names
    };
    let joined = list.iter().map(|n| format!("\"{n}\"")).collect::<Vec<_>>().join(", ");
    format!("{joined}, \"Microsoft YaHei\", system-ui, sans-serif")
}

/// Resolves the CSS sans family list for `app-font-family` setting, registering bundled or custom font bytes.
pub fn sans_list_for_app_font(font_key: &str) -> String {
    let key = font_key.trim();
    match key {
        "" | "MiSans" | "MiSans VF" => {
            register_startup_fonts();
            return SANS_FAMILY_LIST.to_string();
        }
        "Sinter-Regular" | "AiDianFengYaHei" | "Cubic" | "NotoSerifSC-900" => {
            if let Ok(c) = CSS_LIST_CACHE.lock() {
                if let Some(v) = c.get(key) { return v.clone(); }
            }
            let (sfnt, woff2) = match key {
                "Sinter-Regular" => ("Sinter-Regular.otf", "Sinter-Regular.woff2"),
                "AiDianFengYaHei" => ("AiDianFengYaHei.ttf", "AiDianFengYaHei.woff2"),
                "Cubic" => ("Cubic.ttf", "Cubic.woff2"),
                _ => ("NotoSerifSC-900.ttf", "NotoSerifSC-900.woff2"),
            };
            let names = match bundled_font_best(sfnt, woff2) {
                Some(bytes) => rune::text::add_static_font(bytes),
                None => Vec::new(),
            };
            let list = css_list_from_names(names, key);
            if let Ok(mut c) = CSS_LIST_CACHE.lock() { c.insert(key.to_string(), list.clone()); }
            return list;
        }
        _ => {}
    }
    // Custom font from `app-custom-fonts` records (`value`, `data` base64, `format`).
    if let Some(recs) = crate::api::read_setting::<Vec<serde_json::Value>>("app-custom-fonts") {
        for rec in recs {
            let val = rec.get("value").and_then(|v| v.as_str()).unwrap_or("");
            if val != key { continue; }
            if let Some(mut data) = rec.get("data").and_then(|v| v.as_str()) {
                if let Some(pos) = data.find(";base64,") { data = &data[pos + 8..]; }
                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data) {
                    let names = rune::text::add_font(bytes);
                    if !names.is_empty() {
                        return css_list_from_names(names, key);
                    }
                }
            }
        }
    }
    // Unknown font: keep MiSans first with custom family before fallback so named lookup still works if registered.
    format!("\"{key}\", {SANS_FAMILY_LIST}")
}

/// Registers all saved custom fonts into Rune's global font collection at startup.
pub fn register_custom_fonts_startup() {
    if let Some(recs) = crate::api::read_setting::<Vec<serde_json::Value>>("app-custom-fonts") {
        for rec in recs {
            if let Some(mut data) = rec.get("data").and_then(|v| v.as_str()) {
                if let Some(pos) = data.find(";base64,") { data = &data[pos + 8..]; }
                if let Ok(bytes) = base64::engine::general_purpose::STANDARD.decode(data) {
                    let _ = rune::text::add_font(bytes);
                }
            }
        }
    }
}
