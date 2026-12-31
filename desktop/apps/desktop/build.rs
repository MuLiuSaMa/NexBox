//! Build script for the `nexbox-rune` package (lib + `NexBox` bin).

fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() != Ok("windows") {
        return;
    }

    println!("cargo:rustc-link-arg-bin=NexBox=/STACK:33554432");
    // Plain rustc-link-arg applies to bins AND test executables; `desktop/build.rs`'s `rustc-link-arg-bins`
    // never reaches package nexbox-rune's bin. Delay-load NVAPI so non-NVIDIA PCs and `main()` don't pay it.
    for dll in [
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
    ] {
        println!("cargo:rustc-link-arg=/DELAYLOAD:{dll}");
    }
    println!("cargo:rustc-link-lib=delayimp");

    let manifest_dir = std::path::PathBuf::from(
        std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"),
    );
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let icon = manifest_dir.join("../..").join("icons").join("icon.ico");

    let manifest_path = out_dir.join("NexBox.manifest");
    let xml = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<assembly xmlns=\"urn:schemas-microsoft-com:asm.v1\" manifestVersion=\"1.0\">\n\
  <assemblyIdentity type=\"win32\" name=\"MuLiu.NexBox\" version=\"1.0.0.0\"/>\n\
  <trustInfo xmlns=\"urn:schemas-microsoft-com:asm.v3\">\n\
    <security>\n\
      <requestedPrivileges>\n\
        <requestedExecutionLevel level=\"asInvoker\" uiAccess=\"false\"/>\n\
      </requestedPrivileges>\n\
    </security>\n\
  </trustInfo>\n\
  <compatibility xmlns=\"urn:schemas-microsoft-com:compatibility.v1\">\n\
    <application>\n\
      <supportedOS Id=\"{8e0f7a12-bfb3-4fe8-b9a5-48fd50a15a9a}\"/>\n\
    </application>\n\
  </compatibility>\n\
  <application xmlns=\"urn:schemas-microsoft-com:asm.v3\">\n\
    <windowsSettings>\n\
      <dpiAware xmlns=\"http://schemas.microsoft.com/SMI/2005/WindowsSettings\">true/pm</dpiAware>\n\
      <dpiAwareness xmlns=\"http://schemas.microsoft.com/SMI/2016/WindowsSettings\">PerMonitorV2, PerMonitor</dpiAwareness>\n\
      <heapType xmlns=\"http://schemas.microsoft.com/SMI/2020/WindowsSettings\">SegmentHeap</heapType>\n\
    </windowsSettings>\n\
  </application>\n\
  <dependency>\n\
    <dependentAssembly>\n\
      <assemblyIdentity type=\"win32\" name=\"Microsoft.Windows.Common-Controls\" version=\"6.0.0.0\" processorArchitecture=\"*\" publicKeyToken=\"6595b64144ccf1df\" language=\"*\"/>\n\
    </dependentAssembly>\n\
  </dependency>\n\
</assembly>\n";
    std::fs::write(&manifest_path, xml).expect("write NexBox manifest");

    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "0.0.0".to_string());
    let res = rune_update::win_install::resources::Resources::new(
        &icon,
        &manifest_path,
        "NexBox.exe",
        &version,
    )
    .names("新境盒", "新境盒", "MuLiu");
    rune_update::win_install::resources::embed(&res).expect("embed NexBox windows resources");
}
