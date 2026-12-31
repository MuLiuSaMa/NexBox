//! Build script for the `NexBox.dll` cdylib (`apps/desktop-library`):
//! - Delay-load NVAPI and OpenCode's system DLL list on the DLL (and test executables) so
//!   `LoadLibraryW` doesn't synchronously load driver/COM stacks before the first frame.
//! - Embed icon (#1) + version info into the DLL: `rune-window`'s `get_instance_handle()` resolves
//!   the module containing window code, which is this DLL, not the thin host exe.

const DELAY_LOADED: &[&str] = &[
    "nvapi64.dll",
    "comctl32.dll",
    "uiautomationcore.dll",
    "wintrust.dll",
    "crypt32.dll",
    "setupapi.dll",
    "ws2_32.dll",
    "winmm.dll",
    "oleaut32.dll",
    "ole32.dll",
    "shell32.dll",
    "dwrite.dll",
    "dxgi.dll",
    "psapi.dll",
    "iphlpapi.dll",
    "powrprof.dll",
    "ktmw32.dll",
    "dbghelp.dll",
    "userenv.dll",
];

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    for dll in DELAY_LOADED {
        println!("cargo:rustc-link-arg=/DELAYLOAD:{dll}");
    }
    println!("cargo:rustc-link-lib=delayimp");
    println!("cargo:rerun-if-changed=build.rs");

    let manifest_dir = std::path::PathBuf::from(
        std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"),
    );
    let icon = manifest_dir.join("../..").join("icons").join("icon.ico");
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_default();
    if let Err(e) = rune_update::win_install::resources::embed_library(
        &icon,
        "NexBox.dll",
        &version,
        "新境盒",
        "新境盒",
        "MuLiu",
    ) {
        panic!("{e}");
    }
}
