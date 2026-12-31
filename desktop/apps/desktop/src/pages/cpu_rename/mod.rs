//! 1:1 Rune port of `src/pages/CpuRenamePage.tsx` (route `/cpu-rename`).

use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use rune::{col, row, text, El, TextEdit, Tx};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};

use crate::icons;
use crate::pages::system_optimizer::common as c;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_3XL};
use crate::ui::SelectOption;
use crate::widgets;

const TAG_SCOPE: &str = "cpu_rename";

static CPU_SYNC_ONCE: std::sync::Once = std::sync::Once::new();
static CPU_SYNC_PENDING: AtomicBool = AtomicBool::new(false);

const INTEL_PRESETS: &[&str] = &[
    "Intel(R) Core(TM) Ultra 9 285K",
    "Intel(R) Core(TM) i9-14900K",
    "Intel(R) Core(TM) i7-14700K",
    "Intel(R) Core(TM) i5-13600K",
    "Intel(R) Xeon(R) W-3495X",
];

const AMD_PRESETS: &[&str] = &[
    "AMD Ryzen 9 9950X3D 16-Core Processor",
    "AMD Ryzen 9 9950X 16-Core Processor",
    "AMD Ryzen 7 9800X3D 8-Core Processor",
    "AMD Ryzen 7 7800X3D 8-Core Processor",
    "AMD Ryzen 5 7600X 6-Core Processor",
    "AMD Ryzen Threadripper PRO 7995WX 96-Cores",
];

const APPLE_PRESETS: &[&str] = &["Apple M4", "Apple M4 Pro", "Apple M4 Max", "Apple M4 Ultra"];

const CUSTOM_TAB_INDEX: usize = 3;

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct CpuInfo {
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub original_name: Option<String>,
    #[serde(default)]
    pub is_backed_up: bool,
}

pub struct State {
    pub mounted: bool,
    pub gen: u64,
    pub info: Option<CpuInfo>,
    pub loading: bool,
    pub tab_index: usize,
    pub selected_name: String,
    pub custom_edit: TextEdit,
    pub applying: bool,
    pub restoring: bool,
    pub clear_applying_on_load: bool,
    pub clear_restoring_on_load: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            mounted: false,
            gen: 0,
            info: None,
            loading: true,
            tab_index: 0,
            selected_name: String::new(),
            custom_edit: TextEdit::default(),
            applying: false,
            restoring: false,
            clear_applying_on_load: false,
            clear_restoring_on_load: false,
        }
    }
}

fn custom_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.cpu_rename.custom_edit
}

fn load_info(s: &mut AppState) {
    let gen = s.pages.cpu_rename.gen;
    c::spawn_gen(TAG_SCOPE, gen, "info", async {
        crate::api::call("get_cpu_rename_info", json!({})).await
    });
}

fn target_name_now(st: &State) -> String {
    let raw = if st.tab_index == CUSTOM_TAB_INDEX { &st.custom_edit.text } else { &st.selected_name };
    raw.trim().to_string()
}

fn do_apply(s: &mut AppState) {
    if s.pages.cpu_rename.applying {
        return;
    }
    let target = target_name_now(&s.pages.cpu_rename);
    if target.is_empty() {
        return;
    }
    let gen = s.pages.cpu_rename.gen;
    s.pages.cpu_rename.applying = true;
    c::spawn_gen(TAG_SCOPE, gen, "apply", async move {
        crate::api::call("apply_cpu_rename", json!({ "newName": target })).await
    });
}

fn on_custom_submit(s: &mut AppState, _tx: &mut Tx) {
    do_apply(s);
}

fn do_restore(s: &mut AppState) {
    if s.pages.cpu_rename.restoring {
        return;
    }
    let gen = s.pages.cpu_rename.gen;
    s.pages.cpu_rename.restoring = true;
    c::spawn_gen(TAG_SCOPE, gen, "restore", async move {
        crate::api::call("restore_cpu_name", json!({})).await
    });
}

fn mount_page(s: &mut AppState) {
    let next_gen = s.pages.cpu_rename.gen.wrapping_add(1).max(1);
    s.pages.cpu_rename = State { mounted: true, gen: next_gen, ..Default::default() };
    load_info(s);
}

fn solidify_btn_spec(b: &mut c::BtnSpec, s: &AppState) {
    if !s.glass_on {
        let pal = s.pal();
        b.bg = pal.solidify_btn_bg(b.bg);
        b.hover_bg = pal.solidify_btn_hover(b.bg, b.hover_bg);
    }
}

fn preset_tab(label: &str, presets: &[&str], selected: &str, s: &AppState) -> El {
    let pal = s.pal();
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x4A5568) }; // gray.600
    let options: Vec<SelectOption> = presets.iter().map(|n| SelectOption::new(*n, *n)).collect();
    col()
        .w_full()
        .child(text(label.to_string()).font(ts(14.0, 600.0)).color(text_color).mb(8.0))
        .child(c::custom_select_ph(
            &format!("cpu-preset-{}", label),
            selected,
            &c::t("cpuRename.selectPlaceholder"),
            &options,
            0.0,
            s,
            |s: &mut AppState, v: String, _tx: &mut Tx| {
                s.pages.cpu_rename.selected_name = v;
            },
        ))
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.cpu_rename;
    let vw = cx.window_width();

    if st.loading || st.applying || st.restoring {
        c::keep_spinning(cx);
    }

    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) }; // gray.900 / #fff
    let text_color = if pal.dark { hex(0x555555) } else { hex(0x4A5568) }; // #555555 / gray.600
    let sub_text_color = if pal.dark { hex(0x888888) } else { hex(0x718096) }; // #888888 / gray.500
    let card_border = pal.solid_card_border();

    // Original model (`info?.original_name || info?.name || ""`)
    let original_model = st
        .info
        .as_ref()
        .map(|i| {
            let orig = i.original_name.as_deref().filter(|x| !x.is_empty()).unwrap_or(&i.name);
            orig.to_string()
        })
        .unwrap_or_default();
    let is_modified = st
        .info
        .as_ref()
        .map(|i| i.original_name.as_deref().filter(|x| !x.is_empty()).map(|o| o != i.name).unwrap_or(false))
        .unwrap_or(false);

    // Status card
    let mut status_head = row()
        .w_full()
        .justify_between()
        .items_center()
        .child(text(c::t("cpuRename.originalModel")).font(ts(14.0, 600.0)).color(heading_color));
    if is_modified {
        status_head = status_head.child(c::badge_styled(
            &c::t("cpuRename.modified"),
            pal.accent.alpha(0.14),
            pal.accent,
            10.0,
            8.0,
            2.0,
            999.0,
            true,
        ));
    }

    let chip_bg = if pal.dark { rgba(255, 255, 255, 0.04) } else { hex(0xF7FAFC) };
    let model_display = if st.loading {
        c::t("cpuRename.loading")
    } else if original_model.is_empty() {
        "--".to_string()
    } else {
        original_model.clone()
    };
    let model_chip = row()
        .w_full()
        .px(12.0)
        .py(12.0)
        .gap(10.0)
        .items_center()
        .radius(32.0)
        .continuous_corners()
        .border(1.0, card_border)
        .fill(chip_bg)
        .child(rune::icon(&icons::Cpu, 18.0).color(pal.accent))
        .child(text(model_display).font(ts_lh(14.0, 600.0, 21.0)).color(heading_color).wrap());

    let current_name_display = if st.loading {
        c::t("cpuRename.loading")
    } else {
        st.info.as_ref().map(|i| i.name.clone()).filter(|n| !n.is_empty()).unwrap_or_else(|| "--".to_string())
    };

    let status_inner = col()
        .w_full()
        .padding(24.0)
        .gap(16.0)
        .child(status_head)
        .child(model_chip)
        .child(
            col()
                .w_full()
                .gap(6.0)
                .child(text(c::t("cpuRename.currentName")).font(ts(12.0, 400.0)).color(sub_text_color))
                .child(
                    text(current_name_display)
                        .font(ts_lh(14.0, if is_modified { 600.0 } else { 400.0 }, 21.0))
                        .color(if is_modified { pal.accent } else { heading_color })
                        .wrap(),
                ),
        )
        .child(text(c::t("cpuRename.restartHint")).font(ts_lh(12.0, 400.0, 12.0 * 1.7)).color(sub_text_color).wrap());
    let status_card = widgets::liquid_glass_card(
        status_inner,
        s,
        widgets::GlassCardOpts { radius: R_3XL, ..Default::default() },
    );

    // Rename card
    let labels = ["Intel".to_string(), "AMD".to_string(), "Apple M4".to_string(), c::t("cpuRename.customTab")];
    let label_refs: Vec<&str> = labels.iter().map(|x| x.as_str()).collect();
    let tabs = crate::ui::island_tab_bar(
        "cpu-rename-tabs",
        &label_refs,
        st.tab_index,
        s,
        cx,
        |s: &mut AppState, idx: usize, _tx: &mut Tx| {
            s.pages.cpu_rename.tab_index = idx;
        },
    );

    let panel_body: El = match st.tab_index {
        0 => preset_tab(&c::t("cpuRename.intelPresets"), INTEL_PRESETS, &st.selected_name, s),
        1 => preset_tab(&c::t("cpuRename.amdPresets"), AMD_PRESETS, &st.selected_name, s),
        2 => preset_tab(&c::t("cpuRename.applePresets"), APPLE_PRESETS, &st.selected_name, s),
        _ => col()
            .w_full()
            .child(text(c::t("cpuRename.customTab")).font(ts(14.0, 600.0)).color(text_color).mb(8.0))
            .child(
                c::TextInputSpec::new("cpu-custom-input", &c::t("cpuRename.placeholder"), s)
                    .radius(32.0)
                    .bg(pal.accent.alpha(0.06))
                    .border_color(pal.accent.alpha(0.38))
                    .focus_border_color(pal.accent)
                    .text_color(heading_color)
                    .placeholder_color(sub_text_color)
                    .max_len(64)
                    .on_submit(on_custom_submit)
                    .build(&st.custom_edit, custom_edit_mut),
            ),
    };
    let tab_panel = col().w_full().py(16.0).child(panel_body);

    let target_name = target_name_now(st);
    let mut apply_spec = c::BtnSpec::new(c::t("cpuRename.apply"), &pal)
        .bg(pal.accent)
        .fg(c::contrast_for(pal.accent))
        .hover_bg(pal.accent.alpha(0.85))
        .w_full(true)
        .disabled(target_name.is_empty())
        .loading(st.applying)
        .loading_text(c::t("cpuRename.applying"));
    solidify_btn_spec(&mut apply_spec, s);
    let apply_btn = apply_spec.build(s, |s: &mut AppState, _tx: &mut Tx| do_apply(s));

    let mut buttons = col().w_full().gap(12.0).pt(4.0).child(apply_btn);
    if st.info.as_ref().map(|i| i.is_backed_up).unwrap_or(false) {
        let mut rspec = c::BtnSpec::from_scheme(c::t("cpuRename.restore"), &pal, s.glass_on, "orange", "outline").w_full(true);
        let rfg = rspec.fg;
        rspec = rspec
            .icon(rune::icon(&icons::RotateCcw, 15.0).color(rfg))
            .loading(st.restoring)
            .loading_text(c::t("cpuRename.restoring"));
        solidify_btn_spec(&mut rspec, s);
        buttons = buttons.child(rspec.build(s, |s: &mut AppState, _tx: &mut Tx| do_restore(s)));
    }

    let rename_inner = col()
        .w_full()
        .padding(24.0)
        .gap(16.0)
        .child(text(c::t("cpuRename.newName")).font(ts(14.0, 600.0)).color(heading_color))
        .child(tabs)
        .child(tab_panel)
        .child(buttons);
    let rename_card = widgets::liquid_glass_card(
        rename_inner,
        s,
        widgets::GlassCardOpts { radius: R_3XL, ..Default::default() },
    );

    let grid: El = if vw >= 992.0 {
        row()
            .w_full()
            .items_start()
            .gap(20.0)
            .child(col().grow(1.0).min_w(0.0).child(status_card))
            .child(col().grow(1.25).min_w(0.0).child(rename_card))
    } else {
        col().w_full().gap(20.0).child(status_card).child(rename_card)
    };

    col()
        .w_full()
        .min_w(0.0)
        .pt(32.0)
        .pb(32.0)
        .key("cpu-rename-page-root")
        .on_mount(|s: &mut AppState, _tx: &mut Tx| mount_page(s))
        .on_unmount(|s: &mut AppState, _tx: &mut Tx| {
            s.pages.cpu_rename.mounted = false;
        })
        .child(
            col()
                .w_full()
                .gap(20.0)
                .child(widgets::page_header(&c::t("cpuRename.title"), None, true, s))
                .child(grid),
        )
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    CPU_SYNC_ONCE.call_once(|| {
        s.listen("cpu-rename-changed", |_s: &mut AppState, _p: &Value| {
            CPU_SYNC_PENDING.store(true, Ordering::SeqCst);
        });
    });

    if !s.pages.cpu_rename.mounted {
        return false;
    }
    let mut changed = false;
    let gen = s.pages.cpu_rename.gen;

    for (sub, res) in c::drain_gen(TAG_SCOPE, gen) {
        match sub.as_str() {
            "info" => {
                {
                    let st = &mut s.pages.cpu_rename;
                    st.loading = false;
                    if st.clear_applying_on_load {
                        st.applying = false;
                        st.clear_applying_on_load = false;
                    }
                    if st.clear_restoring_on_load {
                        st.restoring = false;
                        st.clear_restoring_on_load = false;
                    }
                }
                match res {
                    Ok(v) => {
                        match serde_json::from_value::<CpuInfo>(v) {
                            Ok(info) => s.pages.cpu_rename.info = Some(info),
                            Err(e) => {
                                c::island_toast(s, "cpu", "error", c::t("cpuRename.loadFailed"), Some(e.to_string()), 4000.0, Some(true));
                            }
                        }
                    }
                    Err(e) => {
                        c::island_toast(s, "cpu", "error", c::t("cpuRename.loadFailed"), Some(e), 4000.0, Some(true));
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
                        c::island_toast(s, "cpu", "success", c::t("cpuRename.applied"), Some(msg), 3000.0, Some(true));
                        s.pages.cpu_rename.clear_applying_on_load = true;
                        load_info(s);
                    } else {
                        s.pages.cpu_rename.applying = false;
                        c::island_toast(s, "cpu", "error", c::t("cpuRename.failed"), Some(format!("Error: {msg}")), 5000.0, Some(true));
                    }
                }
                Err(e) => {
                    changed = true;
                    s.pages.cpu_rename.applying = false;
                    c::island_toast(s, "cpu", "error", c::t("cpuRename.failed"), Some(e), 5000.0, Some(true));
                }
            },
            "restore" => match res {
                Ok(v) => {
                    changed = true;
                    let success = v.get("success").and_then(|x| x.as_bool()).unwrap_or(false);
                    let msg = v.get("message").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    if success {
                        c::island_toast(s, "cpu", "success", c::t("cpuRename.restored"), Some(msg), 3000.0, Some(true));
                        {
                            let st = &mut s.pages.cpu_rename;
                            st.custom_edit = TextEdit::default();
                            st.selected_name.clear();
                            st.clear_restoring_on_load = true;
                        }
                        load_info(s);
                    } else {
                        s.pages.cpu_rename.restoring = false;
                        c::island_toast(s, "cpu", "error", c::t("cpuRename.failed"), Some(format!("Error: {msg}")), 5000.0, Some(true));
                    }
                }
                Err(e) => {
                    changed = true;
                    s.pages.cpu_rename.restoring = false;
                    c::island_toast(s, "cpu", "error", c::t("cpuRename.failed"), Some(e), 5000.0, Some(true));
                }
            },
            _ => {}
        }
    }

    if CPU_SYNC_PENDING.load(Ordering::SeqCst) {
        let st = &s.pages.cpu_rename;
        if st.applying || st.restoring || st.loading {
            tx.wake_after(Duration::from_millis(120));
        } else {
            CPU_SYNC_PENDING.store(false, Ordering::SeqCst);
            load_info(s);
            changed = true;
        }
    }

    let _ = now;
    changed
}
