//! 1:1 Rune port of `src/pages/MemoryLimitPage.tsx` (route `/optimize/memory-limit`).

use std::sync::atomic::{AtomicBool, Ordering};

use rune::{col, row, text, El, InputMode, Shadow, TextEdit, Tx};
use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::icons;
use crate::pages::system_optimizer::common as c;
use crate::state::AppState;
use crate::theme::{hex, ts, ts_lh, R_3XL};
use crate::ui::SelectOption;
use crate::widgets;

const TAG_SCOPE: &str = "memory_limit";

static MEMORY_LIMIT_SYNC_ONCE: std::sync::Once = std::sync::Once::new();
static MEMORY_LIMIT_SYNC_PENDING: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MemoryLimitOption {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub label: String,
    #[serde(default)]
    pub limit_gb: f64,
    #[serde(default)]
    pub min_physical_gb: f64,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
pub struct MemoryLimitStatus {
    #[serde(default)]
    pub physical_memory_gb: f64,
    #[serde(default)]
    pub physical_memory_mb: u64,
    #[serde(default)]
    pub current_limit_mb: Option<u64>,
    #[serde(default)]
    pub available_options: Vec<MemoryLimitOption>,
}

pub struct State {
    pub mounted: bool,
    pub gen: u64,
    pub memory_status: Option<MemoryLimitStatus>,
    pub is_loading: bool,
    pub is_applying: bool,
    pub tab_index: usize,
    pub selected_preset: String,
    pub custom_edit: TextEdit,
    pub last_valid_custom: String,
    pub custom_error: String,
    pub pending_op: u8, // 0 none, 1 apply, 2 restore (clears is_applying when status reload finishes)
}

impl Default for State {
    fn default() -> Self {
        Self {
            mounted: false,
            gen: 0,
            memory_status: None,
            is_loading: true,
            is_applying: false,
            tab_index: 0,
            selected_preset: String::new(),
            custom_edit: TextEdit::default(),
            last_valid_custom: String::new(),
            custom_error: String::new(),
            pending_op: 0,
        }
    }
}

fn custom_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.memory_limit.custom_edit
}

fn is_decimal_text(val: &str) -> bool {
    let mut dots = 0usize;
    let mut seen_dot = false;
    let mut frac_digits = 0usize;
    for ch in val.chars() {
        if ch == '.' {
            dots += 1;
            if dots > 1 {
                return false;
            }
            seen_dot = true;
        } else if ch.is_ascii_digit() {
            if seen_dot {
                frac_digits += 1;
                if frac_digits > 2 {
                    return false;
                }
            }
        } else {
            return false;
        }
    }
    true
}

fn on_custom_input(s: &mut AppState, _tx: &mut Tx) {
    let st = &mut s.pages.memory_limit;
    let new_text = st.custom_edit.text.clone();
    if is_decimal_text(&new_text) {
        st.last_valid_custom = new_text;
        st.custom_error.clear();
    } else {
        st.custom_edit.text = st.last_valid_custom.clone();
        let len = st.custom_edit.text.len();
        st.custom_edit.set_caret(len);
    }
}

fn set_custom_value(st: &mut State, val: String) {
    st.last_valid_custom = val.clone();
    st.custom_edit = TextEdit::new(val);
}

fn load_memory_status(s: &mut AppState, initial: bool) {
    let gen = s.pages.memory_limit.gen;
    // React does not set isLoading=true here; isLoading only transitions true->false.
    c::spawn_gen(TAG_SCOPE, gen, "status", async move {
        let r = crate::api::call("get_memory_limit_status", json!({})).await;
        Ok(json!({ "initial": initial, "r": c::pack_res(r) }))
    });
}

fn apply_limit(s: &mut AppState) {
    if s.pages.memory_limit.is_applying {
        return;
    }
    enum Decision {
        Abort,
        WarnSelect,
        Apply(f64),
    }
    let decision = {
        let st = &s.pages.memory_limit;
        if st.tab_index == 1 {
            let custom_value = st.custom_edit.text.clone();
            let trimmed = custom_value.trim();
            if trimmed.is_empty() {
                Decision::Abort
            } else {
                match trimmed.parse::<f64>() {
                    Err(_) => Decision::Abort,
                    Ok(num) if num.is_nan() || num <= 0.0 => Decision::Abort,
                    Ok(num) => {
                        let max_gb = st.memory_status.as_ref().map(|m| m.physical_memory_gb).unwrap_or(0.0);
                        if num < 0.1 || num > max_gb {
                            Decision::Abort
                        } else {
                            Decision::Apply(num)
                        }
                    }
                }
            }
        } else {
            if st.selected_preset.is_empty() {
                Decision::WarnSelect
            } else if let Some(ms) = &st.memory_status {
                match ms.available_options.iter().find(|o| o.id == st.selected_preset) {
                    Some(opt) => Decision::Apply(opt.limit_gb),
                    None => Decision::Abort,
                }
            } else {
                Decision::Abort
            }
        }
    };

    match decision {
        Decision::Abort => {
            // Set custom_error for invalid custom values only (preset abort has no error text).
            if s.pages.memory_limit.tab_index == 1 {
                let raw = s.pages.memory_limit.custom_edit.text.trim().to_string();
                let parsed_ok = !raw.is_empty() && raw.parse::<f64>().map(|n| n > 0.0 && !n.is_nan()).unwrap_or(false);
                let msg = if parsed_ok {
                    c::t("optimization.memoryLimit.outOfRange")
                } else {
                    c::t("optimization.memoryLimit.invalidInput")
                };
                s.pages.memory_limit.custom_error = msg;
            }
        }
        Decision::WarnSelect => {
            c::island_toast(s, "memory", "warning", c::t("optimization.pleaseSelectOptions"), None, 3000.0, Some(true));
        }
        Decision::Apply(limit_gb) => {
            {
                let st = &mut s.pages.memory_limit;
                st.custom_error.clear();
                st.is_applying = true;
                st.pending_op = 1;
            }
            let gen = s.pages.memory_limit.gen;
            c::spawn_gen(TAG_SCOPE, gen, "apply", async move {
                let r = crate::api::call("set_memory_limit", json!({ "limitGb": limit_gb })).await;
                Ok(c::pack_res(r))
            });
        }
    }
}

fn restore_limit(s: &mut AppState) {
    if s.pages.memory_limit.is_applying {
        return;
    }
    {
        let st = &mut s.pages.memory_limit;
        st.is_applying = true;
        st.pending_op = 2;
    }
    let gen = s.pages.memory_limit.gen;
    c::spawn_gen(TAG_SCOPE, gen, "restore", async move {
        let r = crate::api::call("restore_memory_limit", json!({})).await;
        Ok(c::pack_res(r))
    });
}

fn mount_page(s: &mut AppState) {
    let next_gen = s.pages.memory_limit.gen.wrapping_add(1).max(1);
    s.pages.memory_limit = State { mounted: true, gen: next_gen, ..Default::default() };
    load_memory_status(s, true);
}

fn format_memory(removemem_mb: Option<u64>, ms: Option<&MemoryLimitStatus>) -> String {
    match removemem_mb {
        None => c::t("optimization.memoryLimit.noLimit"),
        Some(rm) => {
            let physical = ms.map(|m| m.physical_memory_mb).unwrap_or(0);
            let actual_mb = physical as f64 - rm as f64;
            format!("{:.1} GB", actual_mb / 1024.0)
        }
    }
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.memory_limit;

    if st.is_loading || st.is_applying {
        c::keep_spinning(cx);
    }

    let heading_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) }; // gray.900 / white
    let text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) }; // gray.700 / white
    let sub_text_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) }; // gray.500 / white
    let card_border = pal.solid_card_border();

    let content: El = if st.is_loading {
        text(c::t("optimization.starting")).font(ts(16.0, 400.0)).color(sub_text_color)
    } else {
        // Current status
        let cur_mb_opt = st.memory_status.as_ref().and_then(|m| m.current_limit_mb).filter(|&x| x != 0);
        let phys_gb = st.memory_status.as_ref().map(|m| m.physical_memory_gb).unwrap_or(0.0);
        let badge_bg = if cur_mb_opt.is_some() { hex(0xFF6B9D) } else { pal.accent };
        let status_box = col()
            .w_full()
            .items_start()
            .gap(8.0)
            .padding(16.0)
            .radius(R_3XL)
            .continuous_corners()
            .border(1.0, card_border)
            .child(
                row().w_full().justify_between().items_center()
                    .child(text(format!("{}:", c::t("optimization.memoryLimit.physicalMemory"))).font(ts(14.0, 400.0)).color(sub_text_color))
                    .child(text(format!("{:.1} GB", phys_gb)).font(ts(14.0, 600.0)).color(text_color)),
            )
            .child(
                row().w_full().justify_between().items_center()
                    .child(text(format!("{}:", c::t("optimization.memoryLimit.currentLimit"))).font(ts(14.0, 400.0)).color(sub_text_color))
                    .child(
                        row().px(12.0).py(4.0).radius(999.0).fill(badge_bg).items_center()
                            .child(text(format_memory(cur_mb_opt, st.memory_status.as_ref())).font(ts_lh(14.0, 600.0, 16.8)).color(hex(0x1A1A1A))),
                    ),
            );

        let status_block = col()
            .w_full()
            .child(text(c::t("optimization.memoryLimit.currentStatus")).font(ts(16.0, 600.0)).color(text_color).mb(12.0))
            .child(status_box);

        // Tabs
        let labels = [c::t("optimization.memoryLimit.presetTab"), c::t("optimization.memoryLimit.customTab")];
        let label_refs: Vec<&str> = labels.iter().map(|x| x.as_str()).collect();
        let tabs = crate::ui::island_tab_bar(
            "memory-limit-tabs",
            &label_refs,
            st.tab_index,
            s,
            cx,
            |s: &mut AppState, idx: usize, _tx: &mut Tx| {
                s.pages.memory_limit.tab_index = idx;
            },
        );

        let panel: El = if st.tab_index == 0 {
            let opts: Vec<SelectOption> = st
                .memory_status
                .as_ref()
                .map(|m| {
                    m.available_options
                        .iter()
                        .map(|o| SelectOption::new(o.id.clone(), c::t(&format!("optimization.memoryLimit.options.{}", o.id))))
                        .collect()
                })
                .unwrap_or_default();
            c::custom_select_ph(
                "ml-preset-select",
                &st.selected_preset,
                &c::t("optimization.memoryLimit.selectPreset"),
                &opts,
                0.0,
                s,
                |s: &mut AppState, v: String, _tx: &mut Tx| {
                    s.pages.memory_limit.selected_preset = v;
                },
            )
        } else {
            let mut vc = col()
                .w_full()
                .items_start()
                .gap(8.0)
                .child(
                    c::TextInputSpec::new("ml-custom-input", &c::t("optimization.memoryLimit.customPlaceholder"), s)
                        .text_color(heading_color)
                        .border_color(card_border)
                        .focus_border_color(pal.accent)
                        .input_mode(InputMode::Decimal)
                        .on_input_change(on_custom_input)
                        .build(&st.custom_edit, custom_edit_mut),
                );
            if !st.custom_error.is_empty() {
                vc = vc.child(text(st.custom_error.clone()).font(ts(14.0, 400.0)).color(hex(0xF56565))); // red.400
            }
            vc = vc.child(text(c::t("optimization.memoryLimit.outOfRange")).font(ts(12.0, 400.0)).color(sub_text_color).wrap());
            vc
        };

        let select_block = col()
            .w_full()
            .child(text(c::t("optimization.memoryLimit.selectLimit")).font(ts(16.0, 600.0)).color(text_color).mb(12.0))
            .child(tabs)
            .child(col().w_full().py(16.0).child(panel));

        // Action buttons (h=56, radius 3xl=48, font 16 weight 700)
        let apply_bg = if s.glass_on { pal.accent } else { pal.solidify_btn_bg(pal.accent) };
        let apply_hover = if s.glass_on { pal.accent.alpha(0.85) } else { pal.solidify_btn_hover(apply_bg, pal.accent.alpha(0.85)) };
        let apply_btn = c::BtnSpec::new(c::t("optimization.memoryLimit.applyLimit"), &pal)
            .icon(rune::icon(&icons::Cpu, 20.0).color(hex(0x1A1A1A)))
            .bg(apply_bg)
            .fg(hex(0x1A1A1A))
            .hover_bg(apply_hover)
            .h(56.0)
            .px(24.0)
            .fs(16.0)
            .fw(700.0)
            .radius(R_3XL)
            .grow(1.0)
            .loading(st.is_applying)
            .loading_text(c::t("optimization.optimizing"))
            .shadow(Shadow { x: 0.0, y: 4.0, blur: 20.0, spread: -5.0, color: pal.accent.alpha(0.5), inset: false })
            .build(s, |s: &mut AppState, _tx: &mut Tx| apply_limit(s));

        let restore_bg = if pal.dark { hex(0x1A202C) } else { hex(0xFFFFFF) };
        let restore_fg = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
        let restore_border = if pal.dark { hex(0x4A5568) } else { hex(0xCBD5E0) }; // gray.700 / gray.300
        let restore_hover = if pal.dark { hex(0x2D3748) } else { hex(0xF7FAFC) };
        let restore_btn = c::BtnSpec::new(c::t("optimization.memoryLimit.restoreLimit"), &pal)
            .icon(rune::icon(&icons::AlertTriangle, 20.0).color(restore_fg))
            .bg(restore_bg)
            .fg(restore_fg)
            .hover_bg(restore_hover)
            .border_color(restore_border)
            .h(56.0)
            .px(24.0)
            .fs(16.0)
            .fw(700.0)
            .radius(R_3XL)
            .grow(1.0)
            .loading(st.is_applying)
            .loading_text(c::t("optimization.optimizing"))
            .build(s, |s: &mut AppState, _tx: &mut Tx| restore_limit(s));

        let btn_row = row().w_full().gap(16.0).pt(8.0).child(apply_btn).child(restore_btn);

        col()
            .w_full()
            .items_start()
            .gap(24.0)
            .child(status_block)
            .child(select_block)
            .child(btn_row)
    };

    let card_inner = col().w_full().padding(24.0).child(content);
    let card = widgets::liquid_glass_card(card_inner, s, widgets::GlassCardOpts { radius: R_3XL, ..Default::default() });

    col()
        .w_full()
        .min_w(0.0)
        .pt(32.0)
        .key("memory-limit-page-root")
        .on_mount(|s: &mut AppState, _tx: &mut Tx| mount_page(s))
        .on_unmount(|s: &mut AppState, _tx: &mut Tx| {
            s.pages.memory_limit.mounted = false;
        })
        .child(widgets::page_header(&c::t("optimization.memoryLimit.title"), None, true, s))
        .child(card)
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    MEMORY_LIMIT_SYNC_ONCE.call_once(|| {
        s.listen("memory-limit-changed", |_s: &mut AppState, _p: &serde_json::Value| {
            MEMORY_LIMIT_SYNC_PENDING.store(true, Ordering::Relaxed);
        });
    });
    if !s.pages.memory_limit.mounted {
        return false;
    }
    if MEMORY_LIMIT_SYNC_PENDING.load(Ordering::Relaxed) {
        if s.pages.memory_limit.is_applying {
            tx.wake_after(std::time::Duration::from_millis(200));
        } else {
            MEMORY_LIMIT_SYNC_PENDING.store(false, Ordering::Relaxed);
            load_memory_status(s, false);
        }
    }
    let mut changed = false;
    let gen = s.pages.memory_limit.gen;

    for (sub, res) in c::drain_gen(TAG_SCOPE, gen) {
        match sub.as_str() {
            "status" => {
                let initial = res
                    .as_ref()
                    .ok()
                    .and_then(|v| v.get("initial"))
                    .and_then(|b| b.as_bool())
                    .unwrap_or(false);

                if let Ok(env) = &res {
                    if let Some(r_val) = env.get("r") {
                        match c::unpack_owned(r_val) {
                            Ok(v) => match serde_json::from_value::<MemoryLimitStatus>(v) {
                                Ok(status) => {
                                    let mut preset_update: Option<String> = None;
                                    let mut tab_update: Option<usize> = None;
                                    let mut custom_update: Option<String> = None;
                                    let mut clear_initial_fields = false;

                                    if let Some(cur_mb) = status.current_limit_mb.filter(|&x| x != 0) {
                                        let actual_limit_gb = (status.physical_memory_mb as f64 - cur_mb as f64) / 1024.0;
                                        let matching = status
                                            .available_options
                                            .iter()
                                            .find(|opt| (opt.limit_gb - actual_limit_gb).abs() < 0.05);
                                        if let Some(opt) = matching {
                                            preset_update = Some(opt.id.clone());
                                            if initial {
                                                tab_update = Some(0);
                                            }
                                        } else if initial {
                                            custom_update = Some(format!("{:.1}", actual_limit_gb));
                                            tab_update = Some(1);
                                        }
                                    } else if initial || !s.pages.memory_limit.is_applying {
                                        clear_initial_fields = true;
                                    }

                                    let st = &mut s.pages.memory_limit;
                                    if let Some(p) = preset_update { st.selected_preset = p; }
                                    if let Some(t) = tab_update { st.tab_index = t; }
                                    if let Some(cv) = custom_update { set_custom_value(st, cv); }
                                    if clear_initial_fields {
                                        st.selected_preset.clear();
                                        set_custom_value(st, String::new());
                                    }
                                    st.memory_status = Some(status);
                                }
                                Err(e) => {
                                    c::island_toast(s, "memory", "error", c::t("optimization.error"), Some(e.to_string()), 5000.0, Some(true));
                                }
                            },
                            Err(e) => {
                                c::island_toast(s, "memory", "error", c::t("optimization.error"), Some(e), 5000.0, Some(true));
                            }
                        }
                    }
                } else if let Err(e) = res {
                    c::island_toast(s, "memory", "error", c::t("optimization.error"), Some(e), 5000.0, Some(true));
                }

                {
                    let st = &mut s.pages.memory_limit;
                    st.is_loading = false;
                    if st.pending_op != 0 {
                        st.is_applying = false;
                        st.pending_op = 0;
                    }
                }
                changed = true;
            }
            "apply" => match res {
                Ok(env) => match c::unpack_owned(&env) {
                    Ok(v) => {
                    changed = true;
                        let success = v.get("success").and_then(|x| x.as_bool()).unwrap_or(false);
                        let msg = v.get("message").and_then(|x| x.as_str()).unwrap_or("").to_string();
                        if success {
                            let desc = format!("{}\n{}", msg, c::t("optimization.memoryLimit.requiresRestart"));
                            c::island_toast(s, "memory", "success", c::t("optimization.memoryLimit.limitApplied"), Some(desc), 7000.0, Some(true));
                            s.pages.memory_limit.pending_op = 1;
                            load_memory_status(s, false);
                        } else {
                            s.pages.memory_limit.is_applying = false;
                            s.pages.memory_limit.pending_op = 0;
                        }
                    }
                    Err(e) => {
                    changed = true;
                        s.pages.memory_limit.is_applying = false;
                        s.pages.memory_limit.pending_op = 0;
                        c::island_toast(s, "memory", "error", c::t("optimization.error"), Some(e), 5000.0, Some(true));
                    }
                },
                Err(e) => {
                    s.pages.memory_limit.is_applying = false;
                    s.pages.memory_limit.pending_op = 0;
                    c::island_toast(s, "memory", "error", c::t("optimization.error"), Some(e), 5000.0, Some(true));
                }
            },
            "restore" => match res {
                Ok(env) => match c::unpack_owned(&env) {
                    Ok(v) => {
                    changed = true;
                        let success = v.get("success").and_then(|x| x.as_bool()).unwrap_or(false);
                        let msg = v.get("message").and_then(|x| x.as_str()).unwrap_or("").to_string();
                        if success {
                            let desc = format!("{}\n{}", msg, c::t("optimization.memoryLimit.requiresRestart"));
                            c::island_toast(s, "memory", "success", c::t("optimization.memoryLimit.limitRestored"), Some(desc), 7000.0, Some(true));
                            {
                                let st = &mut s.pages.memory_limit;
                                st.selected_preset.clear();
                                set_custom_value(st, String::new());
                                st.custom_error.clear();
                            }
                            s.pages.memory_limit.pending_op = 2;
                            load_memory_status(s, false);
                        } else {
                            s.pages.memory_limit.is_applying = false;
                            s.pages.memory_limit.pending_op = 0;
                        }
                    }
                    Err(e) => {
                    changed = true;
                        s.pages.memory_limit.is_applying = false;
                        s.pages.memory_limit.pending_op = 0;
                        c::island_toast(s, "memory", "error", c::t("optimization.error"), Some(e), 5000.0, Some(true));
                    }
                },
                Err(e) => {
                    s.pages.memory_limit.is_applying = false;
                    s.pages.memory_limit.pending_op = 0;
                    c::island_toast(s, "memory", "error", c::t("optimization.error"), Some(e), 5000.0, Some(true));
                }
            },
            _ => {}
        }
    }

    let _ = (now, tx);
    changed
}
