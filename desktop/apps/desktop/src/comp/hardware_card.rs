//! HardwareModelCard.tsx (`HardwareModelCard()` no props).
//! OWNER: Hardware agent. Keep `hardware_model_card` signature unchanged (HomePage also calls it).

use rune::{col, row, text, El, Shadow};

use crate::i18n::t;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts};
use crate::ui;
use crate::widgets::{liquid_glass_card, GlassCardOpts};

use crate::pages::hardware::{bridge, hw_data};

fn js_or(s: String, fb: &str) -> String {
    if s.is_empty() { fb.to_string() } else { s }
}

fn shell(inner: El, s: &AppState) -> El {
    liquid_glass_card(
        inner,
        s,
        GlassCardOpts::default(),
    )
    .min_w(260.0)
    .max_w(360.0)
    .box_shadow(Shadow {
        x: 0.0,
        y: 1.0,
        blur: 3.0,
        spread: 0.0,
        color: rgba(0, 0, 0, 0.10),
        inset: false,
    })
}

fn memory_summary(mems: &[hw_data::MemoryInfo], display_count: usize) -> Option<String> {
    if mems.is_empty() {
        return None;
    }
    let part_numbers: Vec<String> = mems
        .iter()
        .map(|m| m.part_number.trim().to_string())
        .filter(|p| !p.is_empty() && p != "未知")
        .collect();

    if !part_numbers.is_empty() {
        let mut counts: Vec<(String, usize)> = Vec::new();
        for pn in part_numbers {
            if let Some(entry) = counts.iter_mut().find(|(k, _)| *k == pn) {
                entry.1 += 1;
            } else {
                counts.push((pn, 1));
            }
        }
        // 固件漏报内存条时，若上报的型号一致，条数按后端推断的展示条数修正
        if counts.len() == 1 && display_count > mems.len() {
            counts[0].1 = display_count;
        }
        let parts: Vec<String> = counts
            .into_iter()
            .map(|(pn, cnt)| if cnt > 1 { format!("{} x{}", pn, cnt) } else { pn })
            .collect();
        return Some(parts.join("; "));
    }

    let mut cap_counts: Vec<(i64, usize)> = Vec::new();
    for m in mems {
        let c = m.capacity_gb.round() as i64;
        if let Some(entry) = cap_counts.iter_mut().find(|(k, _)| *k == c) {
            entry.1 += 1;
        } else {
            cap_counts.push((c, 1));
        }
    }
    let parts: Vec<String> = cap_counts
        .into_iter()
        .map(|(cap, cnt)| if cnt > 1 { format!("{}GB x{}", cap, cnt) } else { format!("{}GB", cap) })
        .collect();
    Some(parts.join("; "))
}

pub fn hardware_model_card(s: &AppState) -> El {
    let pal = s.pal();

    // Shared application-level cache (mirrors `useAppStartup().hardwareInfo` + `getOsVersion` effect).
    hw_data::ensure_hw_loaded();
    hw_data::ensure_os_short();

    let hw = hw_data::shared_hw();
    let loading = hw_data::hw_loading() && hw.is_none();

    if loading {
        let txt = js_or(t("home.hardwareModel.loading"), &t("home.loading"));
        return shell(
            row()
                .px(12.0)
                .py(8.0)
                .items_center()
                .gap(12.0)
                .child(ui::spinner(16.0, pal.text, bridge::spin_angle(s.now)))
                .child(text(txt).font(ts(14.0, 400.0)).color(pal.text)),
            s,
        );
    }

    let Some(hardware) = hw else {
        let txt = js_or(t("home.hardwareModel.unknown"), "未知型号");
        return shell(
            row()
                .px(12.0)
                .py(8.0)
                .child(text(txt).font(ts(14.0, 400.0)).color(pal.text)),
            s,
        );
    };

    let label_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) };
    let value_c = if pal.dark { hex(0xE6E6E6) } else { hex(0x1A202C) };

    let mut lines: Vec<(String, String)> = Vec::new();

    if !hardware.cpu.name.is_empty() {
        lines.push((t("hardware.processor"), hardware.cpu.name.clone()));
    }

    for (idx, g) in hardware.gpu.iter().enumerate() {
        let label = if idx == 0 { t("hardware.gpu") } else { format!("{} {}", t("hardware.gpu"), idx + 1) };
        lines.push((label, g.name.clone()));
    }

    let (mem_total_gb, mem_count) = hw_data::memory_display_totals(&hardware);
    if let Some(mem_summary) = memory_summary(&hardware.memory, mem_count) {
        let total_gb = mem_total_gb;
        let total_str = if total_gb % 1.0 == 0.0 {
            format!("{}GB", total_gb.round() as i64)
        } else {
            format!("{}GB", bridge::to_fixed(total_gb, 1))
        };
        let total_label = t("hardware.totalCapacity");
        lines.push((t("hardware.ram"), format!("{} · {}: {}", mem_summary, total_label, total_str)));
    }

    lines.push((t("hardware.motherboard"), hardware.motherboard.product.clone()));

    if !hardware.disk.is_empty() {
        let disk_list: Vec<String> = hardware.disk
            .iter()
            .map(|d| format!("{} ({}GB)", d.model, bridge::to_fixed(d.size_gb, 0)))
            .collect();
        let disk_display = if disk_list.len() <= 2 {
            disk_list.join("; ")
        } else {
            format!("{} +{}", disk_list[..2].join("; "), disk_list.len() - 2)
        };
        lines.push((t("hardware.storage"), disk_display));
    }

    if let Some(os) = hw_data::os_short() {
        if !os.is_empty() {
            lines.push((t("hardware.os"), os));
        }
    }

    let mut stack = col().px(12.0).py(8.0).gap(4.0).items_start().w_full();
    for (label, value) in lines {
        stack = stack.child(
            col()
                .w_full()
                .items_start()
                .child(text(label).font(ts(12.0, 400.0)).color(label_c).wrap().max_w_full())
                .child(text(value).font(ts(14.0, 600.0)).color(value_c).wrap().max_w_full()),
        );
    }

    shell(stack, s)
}
