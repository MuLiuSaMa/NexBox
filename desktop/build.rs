fn main() {
    compress_winapp2_ini();

    #[cfg(target_os = "windows")]
    {
        use std::path::PathBuf;
        let manifest_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
        let nvapi_lib = manifest_dir.join("..").join("R560-developer").join("amd64").join("nvapi64.lib");
        let nvapi_lib_dir = nvapi_lib.parent().expect("nvapi64.lib parent");
        println!("cargo:rustc-link-search=native={}", nvapi_lib_dir.display());
        println!("cargo:rustc-link-lib=nvapi64");
        println!("cargo:rerun-if-changed={}", nvapi_lib.display());

        build_native_manifest(&manifest_dir);
    }
}

#[cfg(target_os = "windows")]
fn build_native_manifest(manifest_dir: &std::path::Path) {
    let plans_dir = manifest_dir.join("..").join("power-plans");
    println!("cargo:rerun-if-changed={}", plans_dir.display());
    let out_dir = std::path::PathBuf::from(std::env::var_os("OUT_DIR").expect("OUT_DIR"));
    let plans_output = out_dir.ancestors().nth(3).expect("Cargo profile directory").join("power-plans");
    std::fs::create_dir_all(&plans_output).expect("create power-plans directory");
    for entry in std::fs::read_dir(&plans_dir).expect("read power-plans directory") {
        let source = entry.expect("read power plan entry").path();
        if source.extension().and_then(|ext| ext.to_str()) != Some("pow") {
            continue;
        }
        let destination = plans_output.join(source.file_name().expect("power plan filename"));
        let data = std::fs::read(&source).expect("read power plan");
        if std::fs::read(&destination).ok().as_deref() != Some(data.as_slice()) {
            std::fs::write(&destination, &data).expect("copy power plan");
        }
    }

    let profile_dir = out_dir.ancestors().nth(3).expect("Cargo profile directory");
    for (rel_src, rel_dst, exts) in [
        ("resources/icc-presets", "resources/icc-presets", &["icc", "icm"][..]),
        ("resources/binaries/icc-tools", "resources/binaries/icc-tools", &["exe", "dll"][..]),
    ] {
        let src_dir = manifest_dir.join(rel_src);
        println!("cargo:rerun-if-changed={}", src_dir.display());
        if !src_dir.is_dir() {
            continue;
        }
        let dst_dir = profile_dir.join(rel_dst);
        std::fs::create_dir_all(&dst_dir).expect("create icc resource directory");
        for entry in std::fs::read_dir(&src_dir).expect("read icc resource directory") {
            let source = entry.expect("read icc resource entry").path();
            if !source.is_file() {
                continue;
            }
            let ext_ok = source
                .extension()
                .and_then(|ext| ext.to_str())
                .is_some_and(|ext| exts.iter().any(|want| ext.eq_ignore_ascii_case(want)));
            if !ext_ok {
                continue;
            }
            let destination = dst_dir.join(source.file_name().expect("icc resource filename"));
            let data = std::fs::read(&source).expect("read icc resource file");
            if std::fs::read(&destination).ok().as_deref() != Some(data.as_slice()) {
                std::fs::write(&destination, &data).expect("copy icc resource file");
            }
        }
    }

    let assets_dir = manifest_dir.join("native-assets");
    std::fs::create_dir_all(&assets_dir).expect("create native-assets dir");
    let manifest_path = assets_dir.join("app.manifest");
    let xml = "\u{feff}<?xml version=\"1.0\" encoding=\"UTF-8\" standalone=\"yes\"?>\n\
<assembly xmlns=\"urn:schemas-microsoft-com:asm.v1\" manifestVersion=\"1.0\">\n\
  <assemblyIdentity type=\"win32\" name=\"MuLiu.NexBox.Rune\" version=\"1.0.0.0\"/>\n\
  <trustInfo xmlns=\"urn:schemas-microsoft-com:asm.v1\">\n\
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
    if std::fs::read(&manifest_path).ok().as_deref() != Some(xml.as_bytes()) {
        std::fs::write(&manifest_path, xml).expect("write native manifest");
    }
    let icon = manifest_dir.join("icons").join("icon.ico");
    let version = std::env::var("CARGO_PKG_VERSION").unwrap_or_else(|_| "27.2.0".to_string());
    let exe_name = std::env::var("NEXBOX_NATIVE_EXE_NAME").unwrap_or_else(|_| "nexbox.exe".to_string());
    let res = rune_update::win_install::resources::Resources::new(&icon, &manifest_path, &exe_name, &version)
        .names("新境盒", "新境盒", "MuLiu");
    rune_update::win_install::resources::embed(&res).expect("embed native win resources");

    println!("cargo:rustc-link-lib=delayimp");
}

/// Compress `resources/winapp2.ini` with pure-Rust DEFLATE at build time so the embedded
/// rule database occupies ~200 KB instead of ~1.8 MB in `.rdata` (runtime inflates once via LazyLock).
fn compress_winapp2_ini() {
    use std::io::Write;

    let manifest_dir = std::path::PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").expect("CARGO_MANIFEST_DIR"));
    let src = manifest_dir.join("resources").join("winapp2.ini");
    println!("cargo:rerun-if-changed={}", src.display());
    let raw = std::fs::read(&src).expect("read winapp2.ini for embedded compression");

    let mut encoder = flate2::write::DeflateEncoder::new(Vec::new(), flate2::Compression::best());
    encoder.write_all(&raw).expect("compress winapp2.ini");
    let compressed = encoder.finish().expect("finish winapp2.ini compression");

    let out_dir = std::path::PathBuf::from(std::env::var("OUT_DIR").expect("OUT_DIR"));
    std::fs::write(out_dir.join("winapp2.ini.deflate"), compressed).expect("write compressed winapp2.ini");
}
