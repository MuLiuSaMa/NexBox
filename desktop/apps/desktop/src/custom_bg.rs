//! Custom background image storage: keeps large image payloads out of `settings.json`.
//!
//! Picked images used to be stored in `custom-bg-images` as base64 data URLs, which made
//! `settings.json` ~1.8 MB and forced full parse/serialize on every startup and setting write.
//! Payloads now live under `<local app data>/NexBox/custom-backgrounds/` and settings keeps paths.

use base64::Engine as _;
use std::path::PathBuf;

fn store_dir() -> Option<PathBuf> {
    let dir = nexbox_lib::host::default_local_data_dir().join("custom-backgrounds");
    std::fs::create_dir_all(&dir).ok()?;
    Some(dir)
}

fn data_url_to_path(src: &str) -> Option<String> {
    let rest = src.strip_prefix("data:image/")?;
    let (mime, b64) = rest.split_once(";base64,")?;
    if b64.is_empty() {
        return None;
    }
    let ext = match mime {
        "png" => "png",
        "jpeg" | "jpg" => "jpg",
        "webp" => "webp",
        "bmp" => "bmp",
        "gif" => "gif",
        _ => return None,
    };
    let bytes = base64::engine::general_purpose::STANDARD.decode(b64).ok()?;
    if bytes.is_empty() {
        return None;
    }
    let mut h: u64 = 0xcbf29ce484222325;
    for &b in &bytes {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    let dir = store_dir()?;
    let path = dir.join(format!("bg-{h:016x}.{ext}"));
    if !path.exists() {
        let tmp = dir.join(format!("bg-{h:016x}.{ext}.tmp"));
        std::fs::write(&tmp, &bytes).ok()?;
        if std::fs::rename(&tmp, &path).is_err() {
            let _ = std::fs::remove_file(&tmp);
            return None;
        }
    }
    Some(path.to_string_lossy().to_string())
}

/// Reads the configured background images, migrating legacy data URLs to local files in place.
pub fn load_custom_bg_images() -> Vec<String> {
    let mut images = crate::api::read_setting::<Vec<String>>("custom-bg-images").unwrap_or_default();
    let mut changed = false;
    for img in images.iter_mut() {
        if img.starts_with("data:image/") {
            if let Some(path) = data_url_to_path(img) {
                *img = path;
                changed = true;
            }
        }
    }
    if changed {
        crate::api::write_setting("custom-bg-images", &images);
    }
    images
}

/// Converts a newly picked data URL into a local file path (falls back to the original string).
pub fn normalize_bg_image_src(src: String) -> String {
    if src.starts_with("data:image/") {
        data_url_to_path(&src).unwrap_or(src)
    } else {
        src
    }
}
