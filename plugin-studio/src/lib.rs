//! NexBox Lane A JS plugin host ("plugin-studio") — modeled on Rune's official
//! `examples/psychoscript-panel` and opencode's Lane A `--plugin-dir` / `--plugin-hot` workflow.
//!
//! Edit any `.js` file inside `plugins/<id>/` and save: `script.watch` reloads the sandboxed
//! VM in place (milliseconds, ZERO Rust compile, NO window restart) and restores JS state via
//! `saveHotState` / `loadHotState`.
//!
//! Only depends on `rune` and `rune-psychoscript` (never links the `nexbox_lib` backend), so
//! the host binary is lightweight and is built ONCE.

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use rune::{
    col, el, row, text, AppSpec, Color, Cx, El, TextStyle, Tx, Waker,
};
use rune_psychoscript::{Script, ScriptOptions, Sources};

#[derive(Clone)]
pub struct PluginEntry {
    pub id: String,
    pub title: String,
    pub dir: PathBuf,
}

pub struct StudioState {
    pub root_dir: PathBuf,
    pub hot: bool,
    pub entries: Vec<PluginEntry>,
    pub scripts: HashMap<String, Script>,
    pub selected: String,
    pub scan_sig: u64,
    pub waker: Option<Waker>,
    last_scan: f64,
    last_painted_selected: String,
}

struct Args {
    plugin_dir: PathBuf,
    initial_plugin: Option<String>,
    hot: bool,
}

fn parse_args() -> Args {
    let default_dir = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("..")
        .join("plugins");
    let mut plugin_dir = default_dir;
    let mut initial_plugin = None;
    let mut hot = true;

    let mut it = std::env::args().skip(1);
    while let Some(arg) = it.next() {
        match arg.as_str() {
            "--plugin-dir" => {
                if let Some(v) = it.next() {
                    plugin_dir = PathBuf::from(v);
                }
            }
            "--plugin" => {
                initial_plugin = it.next();
            }
            "--plugin-hot" => hot = true,
            "--no-plugin-hot" => hot = false,
            "--help" | "-h" => {
                println!(
                    "NexBox Lane A plugin studio\n\
                     Usage: nexbox-plugin-studio [--plugin-dir <dir>] [--plugin <id>] [--plugin-hot|--no-plugin-hot]"
                );
                std::process::exit(0);
            }
            _ => {}
        }
    }

    Args {
        plugin_dir,
        initial_plugin,
        hot,
    }
}

/// Simple, dependency-free line parser for `name = "..."` in a plugin's `plugin.toml`.
fn read_plugin_title(dir: &Path, fallback_id: &str) -> String {
    let toml_path = dir.join("plugin.toml");
    if let Ok(txt) = std::fs::read_to_string(toml_path) {
        for line in txt.lines() {
            let line = line.trim();
            if let Some(rest) = line.strip_prefix("name") {
                let rest = rest.trim_start();
                if let Some(val) = rest.strip_prefix('=') {
                    let val = val.trim().trim_matches('"').trim();
                    if !val.is_empty() {
                        return val.to_string();
                    }
                }
            }
        }
    }
    fallback_id.to_string()
}

fn scan_plugins(root: &Path) -> Vec<PluginEntry> {
    let mut out = Vec::new();
    if let Ok(rd) = std::fs::read_dir(root) {
        for e in rd.flatten() {
            let p = e.path();
            if p.is_dir() && p.join("init.js").is_file() {
                if let Some(id) = p.file_name().and_then(|s| s.to_str()) {
                    if !id.starts_with('.') {
                        out.push(PluginEntry {
                            id: id.to_string(),
                            title: read_plugin_title(&p, id),
                            dir: p.clone(),
                        });
                    }
                }
            }
        }
    }
    out.sort_by(|a, b| a.id.cmp(&b.id));
    out
}

fn entries_signature(entries: &[PluginEntry]) -> u64 {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for e in entries {
        for b in e.id.as_bytes() {
            h ^= *b as u64;
            h = h.wrapping_mul(0x100_0000_01b3);
        }
        let mt = std::fs::metadata(e.dir.join("plugin.toml"))
            .and_then(|m| m.modified())
            .ok()
            .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
            .map(|d| d.as_secs())
            .unwrap_or(0);
        h ^= mt;
        h = h.wrapping_mul(0x100_0000_01b3);
    }
    h
}

fn make_script(entry: &PluginEntry, hot: bool) -> Option<Script> {
    let sources = match Sources::from_dir(&entry.dir) {
        Ok(s) => s,
        Err(err) => {
            eprintln!("[studio] failed to read {}: {err}", entry.dir.display());
            return None;
        }
    };
    let id = entry.id.clone();
    let options = ScriptOptions::new().on_log(move |level, line| {
        eprintln!("[plugin {}] {level:?}: {line}", id);
    });
    let script = Script::with_options(&entry.id, sources, options);
    if hot {
        if let Err(e) = script.watch(&entry.dir) {
            eprintln!("[studio] watch disabled for {}: {e}", entry.dir.display());
        }
    }
    Some(script)
}

fn init() -> StudioState {
    let args = parse_args();
    let _ = std::fs::create_dir_all(&args.plugin_dir);
    let entries = scan_plugins(&args.plugin_dir);
    let mut scripts = HashMap::new();
    let mut selected = String::new();

    if let Some(want) = &args.initial_plugin {
        if entries.iter().any(|e| &e.id == want) {
            selected = want.clone();
        }
    }
    if selected.is_empty() {
        if let Some(first) = entries.first() {
            selected = first.id.clone();
        }
    }

    for e in &entries {
        if let Some(sc) = make_script(e, args.hot) {
            scripts.insert(e.id.clone(), sc);
        }
    }
    let sig = entries_signature(&entries);
    StudioState {
        root_dir: args.plugin_dir,
        hot: args.hot,
        entries,
        scripts,
        selected,
        scan_sig: sig,
        waker: None,
        last_scan: 0.0,
        last_painted_selected: String::new(),
    }
}

fn ts(size: f32) -> TextStyle {
    TextStyle::new(size, 400.0).lh(size * 1.4)
}

fn view(s: &StudioState, cx: &mut Cx<StudioState>) -> El {
    let bg = Color::srgb(0x11141C);
    let panel_bg = Color::srgb(0x181D28);
    let text_main = Color::srgb(0xE8ECF4);
    let text_dim = Color::srgb(0x94A0B4);
    let accent = Color::srgb(0x0EA5E9);

    // Left sidebar: plugin switcher (host UI, rarely changes).
    let mut side = col()
        .w(236.0)
        .h_full()
        .px(12.0)
        .py(14.0)
        .gap(8.0)
        .fill(panel_bg)
        .child(text("插件列表").font(ts(15.0)).color(text_main))
        .child(
            text(format!("{} 个插件 · 目录实时监听", s.entries.len()))
                .font(ts(11.0))
                .color(text_dim),
        );

    for e in &s.entries {
        let id = e.id.clone();
        let active = s.selected == e.id;
        let btn = row()
            .key(format!("entry-{}", e.id))
            .w_full()
            .h(36.0)
            .px(12.0)
            .radius(10.0)
            .items_center()
            .fill(if active { accent } else { Color::TRANSPARENT })
            .hover(if active { accent } else { Color::srgb(0x242C3C) })
            .on_press(move |st: &mut StudioState, _tx: &mut Tx| {
                st.selected = id.clone();
            })
            .child(
                text(&e.title)
                    .font(ts(13.0))
                    .color(text_main)
                    .truncate()
                    .grow(1.0)
                    .min_w(0.0),
            );
        side = side.child(btn);
    }

    side = side
        .child(el().grow(1.0))
        .child(
            text("修改 plugins/<name>/*.js\n保存即热重载 · 0ms Rust 编译\n计数/输入状态自动保留")
                .font(ts(11.0))
                .color(text_dim),
        );

    // Top header bar.
    let cur_title = s
        .entries
        .iter()
        .find(|e| e.id == s.selected)
        .map(|e| e.title.as_str())
        .unwrap_or("无插件");
    let hot_label = if s.hot { "HOT RELOAD ON" } else { "HOT RELOAD OFF" };
    let header = row()
        .w_full()
        .h(48.0)
        .px(16.0)
        .gap(10.0)
        .items_center()
        .fill(panel_bg)
        .child(text("NexBox · Lane A 插件热重载").font(ts(14.0)).color(text_main))
        .child(
            text(format!("当前: {cur_title}"))
                .font(ts(12.0))
                .color(text_dim),
        )
        .child(el().grow(1.0))
        .child(text(hot_label).font(ts(12.0)).color(accent))
        .child(
            row()
                .px(10.0)
                .py(4.0)
                .radius(8.0)
                .fill(Color::srgb(0x242C3C))
                .on_press(|st: &mut StudioState, _tx: &mut Tx| {
                    let next = !st.hot;
                    st.hot = next;
                    // Re-create scripts to attach/detach file watchers cleanly.
                    let entries = st.entries.clone();
                    st.scripts.clear();
                    for e in &entries {
                        if let Some(sc) = make_script(e, st.hot) {
                            if let Some(w) = &st.waker {
                                sc.set_waker(w.clone());
                            }
                            st.scripts.insert(e.id.clone(), sc);
                        }
                    }
                })
                .child(text("切换热重载").font(ts(12.0)).color(text_main)),
        );

    // Right main area: renders the live PsychoScript VM view (memoized by script.version()).
    let body: El = if let Some(sc) = s.scripts.get(&s.selected) {
        col()
            .w_full()
            .h_full()
            .grow(1.0)
            .fill(bg)
            .child(sc.view(cx))
    } else {
        col()
            .w_full()
            .h_full()
            .grow(1.0)
            .px(24.0)
            .py(24.0)
            .fill(bg)
            .child(text("在 plugins/ 下新建一个含 init.js 的文件夹即可自动出现插件").font(ts(14.0)).color(text_dim))
    };

    col().w_full().h_full().child(header).child(
        row().w_full().grow(1.0).h_full().child(side).child(body),
    )
}

fn setup(s: &mut StudioState, waker: Waker) {
    for sc in s.scripts.values() {
        sc.set_waker(waker.clone());
    }
    s.waker = Some(waker);
}

fn poll(s: &mut StudioState, now_s: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    for sc in s.scripts.values() {
        if sc.poll(now_s, tx) {
            changed = true;
        }
    }

    // Scan directory every 0.5s for added/removed plugins (cheap: directory entries only).
    if now_s - s.last_scan >= 0.5 {
        s.last_scan = now_s;
        let entries = scan_plugins(&s.root_dir);
        let sig = entries_signature(&entries);
        if sig != s.scan_sig {
            s.scan_sig = sig;
            // Load new plugins.
            for e in &entries {
                if !s.scripts.contains_key(&e.id) {
                    if let Some(sc) = make_script(e, s.hot) {
                        if let Some(w) = &s.waker {
                            sc.set_waker(w.clone());
                        }
                        s.scripts.insert(e.id.clone(), sc);
                    }
                }
            }
            // Drop removed plugins.
            s.scripts.retain(|id, _| entries.iter().any(|e| &e.id == id));
            s.entries = entries;
            if !s.entries.iter().any(|e| e.id == s.selected) {
                s.selected = s.entries.first().map(|e| e.id.clone()).unwrap_or_default();
            }
            changed = true;
        }
    }

    if s.last_painted_selected != s.selected {
        s.last_painted_selected = s.selected.clone();
        changed = true;
    }

    changed
}

pub fn start() {
    let spec = AppSpec {
        setup: Some(setup),
        poll: Some(poll),
        ..AppSpec::new("NexBox Lane A 插件热重载工作台", (1120.0, 740.0), init, view)
    };
    rune::run(spec);
}
