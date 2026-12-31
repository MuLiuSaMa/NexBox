//! 1:1 Rune port of `src/pages/GpuRenamePage.tsx` (route `/gpu-rename`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rune::{col, row, text, El, TextEdit, Tx};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::pages::system_optimizer::common as c;
use crate::state::AppState;
use crate::theme::{hex, ts, R_3XL};
use crate::ui::SelectOption;
use crate::widgets;

const TAG_SCOPE: &str = "gpu_rename";

static GPU_SYNC_ONCE: std::sync::Once = std::sync::Once::new();
static GPU_SYNC_PENDING: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GpuInfo {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub is_integrated: bool,
    #[serde(default)]
    pub original_name: Option<String>,
    #[serde(default)]
    pub is_backed_up: bool,
    #[serde(default)]
    pub key_path: String,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct GpuOption {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub category: String,
}

pub struct State {
    pub mounted: bool,
    pub gen: u64,
    pub gpu_list: Vec<GpuInfo>,
    pub gpu_options: Vec<GpuOption>,
    pub target_gpu_key: String,
    pub selected_option: String,
    pub loading: bool,
    pub applying: bool,
    pub restoring: bool,
    pub restarting: bool,
    pub tab_index: usize,
    pub custom_edit: TextEdit,
    pub clear_after_load: u8, // bit 0: clear applying, bit 1: clear restoring
}

impl Default for State {
    fn default() -> Self {
        Self {
            mounted: false,
            gen: 0,
            gpu_list: Vec::new(),
            gpu_options: Vec::new(),
            target_gpu_key: String::new(),
            selected_option: String::new(),
            loading: true,
            applying: false,
            restoring: false,
            restarting: false,
            tab_index: 0,
            custom_edit: TextEdit::default(),
            clear_after_load: 0,
        }
    }
}

fn custom_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.gpu_rename.custom_edit
}

fn start_load(s: &mut AppState) {
    let gen = s.pages.gpu_rename.gen;
    s.pages.gpu_rename.loading = true;
    c::spawn_gen(TAG_SCOPE, gen, "load", async {
        let (r_list, r_opts) = tokio::join!(
            crate::api::call("get_gpu_list", json!({})),
            crate::api::call("get_gpu_options", json!({})),
        );
        let list = r_list?;
        let options = r_opts?;
        Ok(json!({ "list": list, "options": options }))
    });
}

fn start_sync_list(s: &mut AppState) {
    let gen = s.pages.gpu_rename.gen;
    c::spawn_gen(TAG_SCOPE, gen, "sync_list", async {
        crate::api::call("get_gpu_list", json!({})).await
    });
}

fn apply_check(s: &AppState) -> Option<String> {
    let st = &s.pages.gpu_rename;
    if st.applying {
        return None;
    }
    let target_name = if st.tab_index == 1 {
        let t = st.custom_edit.text.trim().to_string();
        if t.is_empty() {
            return Some(String::new()); // warning
        }
        t
    } else {
        if st.selected_option.is_empty() {
            return Some(String::new()); // warning
        }
        match st.gpu_options.iter().find(|o| o.id == st.selected_option) {
            Some(g) => g.name.clone(),
            None => return None,
        }
    };
    if st.target_gpu_key.is_empty() {
        return Some(String::new()); // warning
    }
    Some(target_name)
}

fn do_apply(s: &mut AppState) {
    match apply_check(s) {
        None => {}
        Some(name) if name.is_empty() => {
            c::island_toast(s, "gpu", "warning", c::t("gpuRename.selectGpu"), None, 2000.0, Some(true));
        }
        Some(name) => {
            let target_key = s.pages.gpu_rename.target_gpu_key.clone();
            let gen = s.pages.gpu_rename.gen;
            s.pages.gpu_rename.applying = true;
            c::spawn_gen(TAG_SCOPE, gen, "apply", async move {
                crate::api::call("apply_gpu_rename", json!({ "newName": name, "targetKeyPath": target_key })).await
            });
        }
    }
}

fn do_restore(s: &mut AppState) {
    if s.pages.gpu_rename.restoring {
        return;
    }
    let gen = s.pages.gpu_rename.gen;
    s.pages.gpu_rename.restoring = true;
    c::spawn_gen(TAG_SCOPE, gen, "restore", async move {
        crate::api::call("restore_gpu_name", json!({})).await
    });
}

fn do_restart_driver(s: &mut AppState) {
    if s.pages.gpu_rename.restarting {
        return;
    }
    let gen = s.pages.gpu_rename.gen;
    s.pages.gpu_rename.restarting = true;
    c::spawn_gen(TAG_SCOPE, gen, "restart_driver", async move {
        crate::api::call("restart_graphics_driver", json!({})).await
    });
}

fn mount_page(s: &mut AppState) {
    let next_gen = s.pages.gpu_rename.gen.wrapping_add(1).max(1);
    s.pages.gpu_rename = State { mounted: true, gen: next_gen, ..Default::default() };
    start_load(s);
}

fn solidify_btn_spec(b: &mut c::BtnSpec, s: &AppState) {
    if !s.glass_on {
        let pal = s.pal();
        b.bg = pal.solidify_btn_bg(b.bg);
        b.hover_bg = pal.solidify_btn_hover(b.bg, b.hover_bg);
    }
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.gpu_rename;

    if st.loading || st.applying || st.restoring || st.restarting {
        c::keep_spinning(cx);
    }

    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x4A5568) }; // gray.600 / white
    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) }; // gray.900 / white

    let body: El = if st.loading {
        text(c::t("gpuRename.loading")).font(ts(14.0, 400.0)).color(text_color)
    } else {
        let target_gpu = st.gpu_list.iter().find(|g| g.key_path == st.target_gpu_key);
        let any_backed_up = st.gpu_list.iter().any(|g| g.is_backed_up);

        // Current GPU select
        let target_options: Vec<SelectOption> = st
            .gpu_list
            .iter()
            .map(|g| {
                let label = if g.is_integrated {
                    format!("{} ({})", g.name, c::t("gpuRename.integrated"))
                } else {
                    format!("{} ({})", g.name, c::t("gpuRename.discrete"))
                };
                SelectOption::new(g.key_path.clone(), label)
            })
            .collect();
        let current_box = col()
            .w_full()
            .child(text(c::t("gpuRename.currentGpu")).font(ts(14.0, 600.0)).color(text_color).mb(8.0))
            .child(c::custom_select_ph(
                "gpu-target-select",
                &st.target_gpu_key,
                &c::t("gpuRename.selectPlaceholder"),
                &target_options,
                0.0,
                s,
                |s: &mut AppState, v: String, _tx: &mut Tx| {
                    s.pages.gpu_rename.target_gpu_key = v;
                },
            ));

        // Backup status & original name row
        let mut status_row = row().w_full().items_start().gap(24.0).child(
            col().grow(1.0).min_w(0.0)
                .child(text(c::t("gpuRename.backupStatus")).font(ts(14.0, 400.0)).color(text_color).mb(4.0))
                .child(
                    text(if any_backed_up { c::t("gpuRename.backedUp") } else { c::t("gpuRename.notBackedUp") })
                        .font(ts(16.0, 500.0))
                        .color(if any_backed_up { hex(0x38A169) } else { hex(0xDD6B20) }),
                ),
        );
        if let Some(orig) = target_gpu.and_then(|g| g.original_name.as_ref()).filter(|s| !s.is_empty()) {
            status_row = status_row.child(
                col().grow(1.0).min_w(0.0)
                    .child(text(c::t("gpuRename.originalGpu")).font(ts(14.0, 400.0)).color(text_color).mb(4.0))
                    .child(text(orig.clone()).font(ts(16.0, 500.0)).color(heading_color).wrap()),
            );
        }

        let top_section = col().w_full().gap(12.0).child(current_box).child(status_row);

        // Tabs
        let labels = [c::t("gpuRename.presetTab"), c::t("gpuRename.customTab")];
        let label_refs: Vec<&str> = labels.iter().map(|x| x.as_str()).collect();
        let tabs = crate::ui::island_tab_bar(
            "gpu-rename-tabs",
            &label_refs,
            st.tab_index,
            s,
            cx,
            |s: &mut AppState, idx: usize, _tx: &mut Tx| {
                s.pages.gpu_rename.tab_index = idx;
            },
        );

        let panel: El = if st.tab_index == 0 {
            let low_opts: Vec<SelectOption> = st
                .gpu_options
                .iter()
                .filter(|o| o.category == "low-end")
                .map(|o| SelectOption::new(o.id.clone(), o.name.clone()))
                .collect();
            let high_opts: Vec<SelectOption> = st
                .gpu_options
                .iter()
                .filter(|o| o.category == "high-end")
                .map(|o| SelectOption::new(o.id.clone(), o.name.clone()))
                .collect();
            let low_box = col()
                .w_full()
                .child(text(c::t("gpuRename.lowEnd")).font(ts(14.0, 600.0)).color(text_color).mb(8.0))
                .child(c::custom_select_ph(
                    "gpu-low-select",
                    &st.selected_option,
                    &c::t("gpuRename.selectPlaceholder"),
                    &low_opts,
                    0.0,
                    s,
                    |s: &mut AppState, v: String, _tx: &mut Tx| {
                        s.pages.gpu_rename.selected_option = v;
                    },
                ));
            let high_box = col()
                .w_full()
                .child(text(c::t("gpuRename.highEnd")).font(ts(14.0, 600.0)).color(text_color).mb(8.0))
                .child(c::custom_select_ph(
                    "gpu-high-select",
                    &st.selected_option,
                    &c::t("gpuRename.selectPlaceholder"),
                    &high_opts,
                    0.0,
                    s,
                    |s: &mut AppState, v: String, _tx: &mut Tx| {
                        s.pages.gpu_rename.selected_option = v;
                    },
                ));
            col().w_full().py(16.0).child(low_box).child(high_box.mt(16.0))
        } else {
            col()
                .w_full()
                .py(16.0)
                .child(text(c::t("gpuRename.customTab")).font(ts(14.0, 600.0)).color(text_color).mb(8.0))
                .child(
                    c::TextInputSpec::new("gpu-custom-input", &c::t("gpuRename.customPlaceholder"), s)
                        .text_color(heading_color)
                        .border_color(pal.solid_card_border())
                        .build(&st.custom_edit, custom_edit_mut),
                )
        };

        let tabs_section = col().w_full().mt(16.0).child(tabs).child(panel);

        // Buttons
        let mut apply_spec = c::BtnSpec::new(c::t("gpuRename.apply"), &pal)
            .bg(pal.accent)
            .fg(c::contrast_for(pal.accent))
            .hover_bg(pal.accent.alpha(0.8))
            .w_full(true)
            .loading(st.applying)
            .loading_text(c::t("gpuRename.applying"));
        solidify_btn_spec(&mut apply_spec, s);
        let apply_btn = apply_spec.build(s, |s: &mut AppState, _tx: &mut Tx| do_apply(s));

        let mut actions = col().w_full().gap(12.0).mt(16.0).child(apply_btn);

        if any_backed_up {
            let mut restore_spec = if s.glass_on {
                c::BtnSpec::new(c::t("gpuRename.restore"), &pal)
                    .bg(pal.glass_btn_bg)
                    .fg(pal.glass_btn_fg)
                    .hover_bg(pal.glass_btn_hover)
                    .border_color(pal.glass_btn_border)
                    .glass_blur(s.glass_blur)
            } else {
                c::BtnSpec::new(c::t("gpuRename.restore"), &pal)
                    .bg(pal.solid_gray_bg())
                    .fg(pal.text)
                    .hover_bg(pal.solid_gray_hover())
            }
            .w_full(true)
            .loading(st.restoring)
            .loading_text(c::t("gpuRename.restoring"));
            solidify_btn_spec(&mut restore_spec, s);
            let restore_btn = restore_spec.build(s, |s: &mut AppState, _tx: &mut Tx| do_restore(s));
            actions = actions.child(restore_btn);
        }

        let mut driver_spec = c::BtnSpec::from_scheme(c::t("gpuDriverRestart.restartBtn"), &pal, s.glass_on, "red", "outline")
        .w_full(true)
        .loading(st.restarting)
        .loading_text(c::t("gpuDriverRestart.waiting"));
        solidify_btn_spec(&mut driver_spec, s);
        let driver_btn = driver_spec.build(s, |s: &mut AppState, _tx: &mut Tx| do_restart_driver(s));

        let driver_box = col()
            .w_full()
            .pt(8.0)
            .child(text(c::t("gpuDriverRestart.pageTitle")).font(ts(14.0, 600.0)).color(text_color).mb(8.0))
            .child(text(c::t("gpuDriverRestart.pageDesc")).font(ts(12.0, 400.0)).color(text_color).wrap().mb(12.0))
            .child(driver_btn);

        actions = actions.child(driver_box);

        col().w_full().gap(24.0).items_start().child(top_section).child(tabs_section).child(actions)
    };

    let card_inner = col().w_full().padding(24.0).child(body);
    let card = widgets::liquid_glass_card(card_inner, s, widgets::GlassCardOpts { radius: R_3XL, ..Default::default() });

    let root = col()
        .w_full()
        .min_w(0.0)
        .pt(32.0)
        .key("gpu-rename-page-root")
        .on_mount(|s: &mut AppState, _tx: &mut Tx| mount_page(s))
        .on_unmount(|s: &mut AppState, _tx: &mut Tx| {
            s.pages.gpu_rename.mounted = false;
        })
        .child(widgets::page_header(&c::t("gpuRename.title"), None, true, s))
        .child(card);

    root
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    GPU_SYNC_ONCE.call_once(|| {
        s.listen("gpu-rename-changed", |_s: &mut AppState, _p: &Value| {
            GPU_SYNC_PENDING.store(true, Ordering::SeqCst);
        });
    });

    if !s.pages.gpu_rename.mounted {
        return false;
    }
    let mut changed = false;
    let gen = s.pages.gpu_rename.gen;

    for (sub, res) in c::drain_gen(TAG_SCOPE, gen) {
        match sub.as_str() {
            "load" => {
                {
                    let st = &mut s.pages.gpu_rename;
                    st.loading = false;
                    let f = st.clear_after_load;
                    st.clear_after_load = 0;
                    if f & 1 != 0 { st.applying = false; }
                    if f & 2 != 0 { st.restoring = false; }
                }
                match res {
                    Ok(v) => {
                        let list: Vec<GpuInfo> = serde_json::from_value(v.get("list").cloned().unwrap_or(Value::Array(vec![]))).unwrap_or_default();
                        let options: Vec<GpuOption> = serde_json::from_value(v.get("options").cloned().unwrap_or(Value::Array(vec![]))).unwrap_or_default();
                        let st = &mut s.pages.gpu_rename;
                        let prev_key = st.target_gpu_key.clone();
                        st.gpu_list = list;
                        st.gpu_options = options;
                        let still_valid = !prev_key.is_empty() && st.gpu_list.iter().any(|g| g.key_path == prev_key);
                        if !still_valid {
                            st.target_gpu_key = st
                                .gpu_list
                                .iter()
                                .find(|g| !g.is_integrated)
                                .or_else(|| st.gpu_list.first())
                                .map(|g| g.key_path.clone())
                                .unwrap_or_default();
                        }
                    }
                    Err(e) => {
                        c::island_toast(s, "gpu", "error", c::t("gpuRename.loadError"), Some(e), 3000.0, Some(true));
                    }
                }
                changed = true;
            }
            "apply" => match res {
                Ok(v) => {
                    changed = true;
                    let success = v.get("success").and_then(|x| x.as_bool()).unwrap_or(false);
                    let msg = v.get("message").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    if success {
                        c::island_toast(s, "gpu", "success", c::t("gpuRename.success"), Some(msg), 3000.0, Some(true));
                        s.pages.gpu_rename.clear_after_load |= 1;
                        start_load(s);
                    } else {
                        s.pages.gpu_rename.applying = false;
                        c::island_toast(s, "gpu", "error", c::t("gpuRename.error"), Some(msg), 3000.0, Some(true));
                    }
                }
                Err(e) => {
                    changed = true;
                    s.pages.gpu_rename.applying = false;
                    c::island_toast(s, "gpu", "error", c::t("gpuRename.error"), Some(e), 3000.0, Some(true));
                }
            },
            "restore" => match res {
                Ok(v) => {
                    changed = true;
                    let success = v.get("success").and_then(|x| x.as_bool()).unwrap_or(false);
                    let msg = v.get("message").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    if success {
                        c::island_toast(s, "gpu", "success", c::t("gpuRename.restored"), Some(msg), 3000.0, Some(true));
                        s.pages.gpu_rename.clear_after_load |= 2;
                        start_load(s);
                    } else {
                        s.pages.gpu_rename.restoring = false;
                        c::island_toast(s, "gpu", "error", c::t("gpuRename.error"), Some(msg), 3000.0, Some(true));
                    }
                }
                Err(e) => {
                    changed = true;
                    s.pages.gpu_rename.restoring = false;
                    c::island_toast(s, "gpu", "error", c::t("gpuRename.error"), Some(e), 3000.0, Some(true));
                }
            },
            "restart_driver" => {
                s.pages.gpu_rename.restarting = false;
                match res {
                    Ok(_) => {
                        c::island_toast(s, "gpu", "success", c::t("gpuDriverRestart.success"), None, 3000.0, Some(true));
                    }
                    Err(e) => {
                        c::island_toast(s, "gpu", "error", c::t("gpuDriverRestart.error"), Some(e), 3000.0, Some(true));
                    }
                }
                changed = true;
            }
            "sync_list" => {
                if let Ok(v) = res {
                    if let Ok(list) = serde_json::from_value::<Vec<GpuInfo>>(v) {
                        s.pages.gpu_rename.gpu_list = list;
                        changed = true;
                    }
                }
            }
            _ => {}
        }
    }

    if GPU_SYNC_PENDING.load(Ordering::SeqCst) {
        let st = &s.pages.gpu_rename;
        if st.applying || st.restoring || st.loading {
            tx.wake_after(Duration::from_millis(120));
        } else {
            GPU_SYNC_PENDING.store(false, Ordering::SeqCst);
            start_sync_list(s);
            changed = true;
        }
    }

    let _ = now;
    changed
}
