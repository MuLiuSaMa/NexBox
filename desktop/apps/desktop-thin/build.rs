//! Embeds icon, full app manifest (DPI/UAC/SegmentHeap/supportedOS), and a FIXED resource version
//! into the thin launcher exe so its bytes stay byte-identical across app releases (opencode
//! `apps/desktop-thin` `/Brepro` + `THIN_VERSION` principle). The real product version lives in the DLL.

const THIN_VERSION: &str = "1.0.0";

fn main() {
    if !cfg!(windows) {
        return;
    }
    let manifest_dir = std::path::PathBuf::from(
        std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"),
    );
    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    let icon = manifest_dir.join("../..").join("icons").join("icon.ico");
    println!("cargo:rerun-if-changed={}", icon.display());
    println!("cargo:rerun-if-changed=build.rs");

    let manifest_path = out_dir.join("thin-app.manifest");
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
    std::fs::write(&manifest_path, xml).expect("write thin launcher manifest");

    let res = rune_update::win_install::resources::Resources::new(
        &icon,
        &manifest_path,
        "NexBox.exe",
        THIN_VERSION,
    )
    .names("新境盒", "新境盒", "MuLiu");
    rune_update::win_install::resources::embed(&res).expect("embed thin launcher resources");

    // Main-thread stack reserve is read from the host EXE header (the DLL shares this process stack).
    println!("cargo:rustc-link-arg-bin=nexbox-rune-thin=/STACK:33554432");
    println!("cargo:rustc-link-arg-bin=nexbox-rune-thin=/Brepro");

    if std::env::var("PROFILE").as_deref() == Ok("release") {
        println!("cargo:rustc-link-arg-bin=nexbox-rune-thin=/SUBSYSTEM:WINDOWS");
        println!("cargo:rustc-link-arg-bin=nexbox-rune-thin=/ENTRY:mainCRTStartup");
    }
}
