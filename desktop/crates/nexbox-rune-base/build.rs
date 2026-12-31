//! Builds the i18n tables for `nexbox-rune-base`:
//!
//! - The default language (`zh`) is embedded into the binary as a sorted `&[(&str, &str)]`
//!   table (`OUT_DIR/zh_table.rs`, included by `src/i18n_data.rs`).
//! - Every other language is written beside the built binary as `i18n/<lang>.txt`
//!   (`target/<profile>/i18n/`, picked up by `cargo run` / `dev-fast` and copied next to
//!   `nexbox-rune.exe` by `scripts/build-rune-thin.ps1`), together with a compiled-in
//!   `EXTERNAL` manifest (length + 128-bit FNV-1a) that the runtime verifies before use.
//!
//! This mirrors opencode's `crates/opencode-i18n` bundle layout: only the default locale
//! lives in `.rdata`; the rest is read on demand (keeps the app DLL ~1.3 MB smaller and
//! keeps non-default locale `.rodata` out of every relink).

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};

/// `(language id, file in desktop/locales)`. `zh` is the embedded fallback.
const LOCALES: &[(&str, &str)] = &[
    ("zh", "zh.json"),
    ("en", "en.json"),
    ("zh-TW", "zh-TW.json"),
    ("fr", "fr.json"),
    ("ja", "ja.json"),
    ("de", "de.json"),
];

fn fnv1a_128(bytes: &[u8]) -> (u64, u64) {
    const OFFSET_BASIS: u128 = 0x6c62_272e_07bb_0142_62b8_2175_6295_c58d;
    const PRIME: u128 = 0x0000_0000_0100_0000_0000_0000_0000_013b;
    let mut hash = OFFSET_BASIS;
    for &byte in bytes {
        hash ^= u128::from(byte);
        hash = hash.wrapping_mul(PRIME);
    }
    ((hash >> 64) as u64, hash as u64)
}

fn flatten(prefix: &str, value: &serde_json::Value, out: &mut BTreeMap<String, String>) {
    match value {
        serde_json::Value::Object(map) => {
            for (k, v) in map {
                let key = if prefix.is_empty() { k.clone() } else { format!("{prefix}.{k}") };
                flatten(&key, v, out);
            }
        }
        serde_json::Value::String(s) => {
            if !prefix.is_empty() {
                out.insert(prefix.to_string(), s.clone());
            }
        }
        _ => {}
    }
}

/// Rust string literal with the same escapes the old generated table used.
fn rust_str(s: &str) -> String {
    let mut out = String::with_capacity(s.len() + 2);
    out.push('"');
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '"' => out.push_str("\\\""),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if (c as u32) < 0x20 => {
                let _ = write!(out, "\\u{{{:x}}}", c as u32);
            }
            c => out.push(c),
        }
    }
    out.push('"');
    out
}

/// `key\tvalue` line escaping (inverse of `i18n.rs`'s `unescape`).
fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c => out.push(c),
        }
    }
    out
}

fn main() -> io::Result<()> {
    let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let locales_dir = manifest_dir.join("..").join("..").join("locales");
    println!("cargo:rerun-if-changed=build.rs");
    println!("cargo:rerun-if-changed={}", locales_dir.display());
    for (_, file) in LOCALES {
        println!("cargo:rerun-if-changed={}", locales_dir.join(file).display());
    }

    let out_dir = PathBuf::from(std::env::var("OUT_DIR").unwrap());
    // `target/<profile>/build/<pkg>-<hash>/out` -> `target/<profile>`.
    let profile_dir = out_dir.ancestors().nth(3).map(Path::to_path_buf);
    let ext_dir = profile_dir.as_ref().map(|d| d.join("i18n"));
    if let Some(dir) = &ext_dir {
        fs::create_dir_all(dir)?;
        // Drop stale locale files so removed/renamed locales do not linger.
        if let Ok(entries) = fs::read_dir(dir) {
            for entry in entries.flatten() {
                let path = entry.path();
                if path.extension().and_then(|e| e.to_str()) == Some("txt") {
                    let _ = fs::remove_file(path);
                }
            }
        }
    } else {
        println!("cargo:warning=nexbox-rune-base: could not derive the target profile directory from OUT_DIR; external i18n files were not written");
    }

    let mut zh_table = String::from("pub static ZH: &[(&str, &str)] = &[\n");
    let mut manifest = String::from("pub static EXTERNAL: &[(&str, usize, u64, u64)] = &[\n");

    for (lang, file) in LOCALES {
        let path = locales_dir.join(file);
        let text = fs::read_to_string(&path)
            .map_err(|e| io::Error::new(e.kind(), format!("{}: {e}", path.display())))?;
        let value: serde_json::Value = serde_json::from_str(&text)
            .map_err(|e| io::Error::new(io::ErrorKind::InvalidData, format!("{}: {e}", path.display())))?;
        let mut map = BTreeMap::new();
        flatten("", &value, &mut map);

        if *lang == "zh" {
            for (k, v) in &map {
                let _ = writeln!(zh_table, "    ({}, {}),", rust_str(k), rust_str(v));
            }
        } else {
            let mut body = String::new();
            for (k, v) in &map {
                body.push_str(&escape(k));
                body.push('\t');
                body.push_str(&escape(v));
                body.push('\n');
            }
            let bytes = body.as_bytes();
            let (h1, h2) = fnv1a_128(bytes);
            let _ = writeln!(manifest, "    ({}, {}usize, {}u64, {}u64),", rust_str(lang), bytes.len(), h1, h2);
            if let Some(dir) = &ext_dir {
                fs::write(dir.join(format!("{lang}.txt")), bytes)?;
            }
        }
    }
    zh_table.push_str("];\n");
    manifest.push_str("];\n");
    fs::write(out_dir.join("zh_table.rs"), zh_table)?;
    fs::write(out_dir.join("i18n_manifest.rs"), manifest)?;
    Ok(())
}
