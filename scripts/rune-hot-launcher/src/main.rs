use std::path::{Path, PathBuf};
use std::process::{Command, exit};

fn find_script() -> Option<PathBuf> {
    if let Ok(exe) = std::env::current_exe() {
        for anc in exe.ancestors() {
            let cand = anc.join("scripts").join("rune-hot.py");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        for anc in cwd.ancestors() {
            let cand = anc.join("scripts").join("rune-hot.py");
            if cand.is_file() {
                return Some(cand);
            }
        }
    }
    let fallback = Path::new(env!("CARGO_MANIFEST_DIR")).join("..").join("rune-hot.py");
    if fallback.is_file() {
        return Some(fallback);
    }
    None
}

fn main() {
    let Some(script) = find_script() else {
        eprintln!("[rune-hot] scripts/rune-hot.py not found");
        exit(1);
    };
    let status = Command::new("python").arg(&script).args(std::env::args_os().skip(1)).status();
    match status {
        Ok(s) => exit(s.code().unwrap_or(1)),
        Err(e) => {
            eprintln!("[rune-hot] failed to start python: {e}");
            exit(1);
        }
    }
}
