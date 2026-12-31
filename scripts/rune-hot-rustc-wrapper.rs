use std::env;
use std::ffi::OsString;
use std::process::{Command, exit};

fn main() {
    let args: Vec<OsString> = env::args_os().skip(1).collect();
    if args.is_empty() {
        exit(1);
    }
    let rustc = &args[0];
    let rargs = &args[1..];

    let mut crate_name = String::new();
    let mut emit = String::from("link");
    let mut i = 0;
    while i < rargs.len() {
        let s = rargs[i].to_string_lossy();
        if s == "--crate-name" && i + 1 < rargs.len() {
            crate_name = rargs[i + 1].to_string_lossy().into_owned();
            i += 2;
            continue;
        }
        if let Some(v) = s.strip_prefix("--emit=") {
            emit = v.to_string();
        } else if s == "--emit" && i + 1 < rargs.len() {
            emit = rargs[i + 1].to_string_lossy().into_owned();
            i += 2;
            continue;
        }
        i += 1;
    }

    // 数值类参数（codegen-units / opt-level）不写死，默认完全跟随 Cargo profile 配置；
    // 仅在显式设置环境变量时临时覆盖，方便不改代码直接调参：
    //   NEXBOX_RUSTC_CGU        -> -C codegen-units=<value>（作用于 nexbox_rune_ui / nexbox_lib / nexbox_rune）
    //   NEXBOX_RUSTC_OPT_LEVEL  -> -C opt-level=<value>（作用于 nexbox_rune_ui）
    let cgu = env::var("NEXBOX_RUSTC_CGU").ok().filter(|v| !v.trim().is_empty());
    let opt_level = env::var("NEXBOX_RUSTC_OPT_LEVEL")
        .ok()
        .filter(|v| !v.trim().is_empty());

    let mut extra: Vec<OsString> = Vec::new();
    if crate_name == "nexbox_rune_ui" {
        if let Ok(incr) = env::var("NEXBOX_RUSTC_INCR_DIR") {
            if !incr.is_empty() {
                extra.push(OsString::from("-C"));
                extra.push(OsString::from(format!("incremental={incr}")));
            }
        }
        if let Some(v) = &opt_level {
            extra.push(OsString::from("-C"));
            extra.push(OsString::from(format!("opt-level={v}")));
        }
    }
    if crate_name == "nexbox_lib" && emit.contains("link") {
        // Skip local ThinLTO on the large backend lib: 3-5x faster and far lower peak RAM.
        extra.push(OsString::from("-C"));
        extra.push(OsString::from("lto=off"));
    }
    if (crate_name == "nexbox_rune_ui" || crate_name == "nexbox_rune") && emit.contains("link") {
        // Cargo's default still runs local ThinLTO at -O2.
        extra.push(OsString::from("-C"));
        extra.push(OsString::from("lto=off"));
        if let Ok(linker) = env::var("NEXBOX_RUSTC_LLD") {
            if !linker.is_empty() {
                extra.push(OsString::from("-C"));
                extra.push(OsString::from(format!("linker={linker}")));
            }
        }
    }
    if matches!(crate_name.as_str(), "nexbox_rune_ui" | "nexbox_lib" | "nexbox_rune") {
        if let Some(v) = &cgu {
            extra.push(OsString::from("-C"));
            extra.push(OsString::from(format!("codegen-units={v}")));
        }
    }

    let mut cmd = Command::new(rustc);
    cmd.args(rargs);
    cmd.args(&extra);
    match cmd.status() {
        Ok(st) => exit(st.code().unwrap_or(1)),
        Err(e) => {
            eprintln!("rustc wrapper failed to spawn: {e}");
            exit(1);
        }
    }
}
