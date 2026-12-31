//! Mirrors opencode's apps/desktop-library: the application code lives in a sibling DLL,
//! while the exe stays a small, byte-identical launcher across builds.
//!
//! Only a plain C ABI extern "C" fn() -> i32 entry point crosses the DLL boundary. All Rust
//! types (Rune AppSpec, backend state, allocators) live and stay inside this single DLL module.

#![allow(non_snake_case)]

use std::panic::{AssertUnwindSafe, catch_unwind};

#[no_mangle]
pub extern "C" fn nexbox_rune_app_run() -> i32 {
    match catch_unwind(AssertUnwindSafe(|| {
        // The thin host exe already ran its early elevation check before LoadLibraryW.
        nexbox_rune_ui::bootstrap::mark_elevation_checked();
        nexbox_rune_ui::bootstrap::run_entry();
        0
    })) {
        Ok(code) => code,
        Err(_) => 101,
    }
}
