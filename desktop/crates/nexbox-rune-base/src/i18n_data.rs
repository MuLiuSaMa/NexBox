//! i18n tables generated at build time from `desktop/locales/*.json` (flattened dot keys, sorted).
//!
//! Only the default language (`zh`) is embedded (`ZH`, via `build.rs` -> `OUT_DIR/zh_table.rs`);
//! the other two (`en`, `zh-TW`) ship as `i18n/<lang>.txt` beside the exe and are loaded on demand by
//! `i18n.rs` (same layout as opencode's i18n bundle). `EXTERNAL` lists each external file's
//! byte length and 128-bit FNV-1a hash for verification.

include!(concat!(env!("OUT_DIR"), "/zh_table.rs"));
include!(concat!(env!("OUT_DIR"), "/i18n_manifest.rs"));
