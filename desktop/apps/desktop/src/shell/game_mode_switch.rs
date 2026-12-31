//! 1:1 port of `src/components/ui/game-mode-switch.tsx` (title-bar game mode capsule + settings popover).

use rune::{col, icon, row, text, BackdropBlur, Color, El, Shadow, Side, Align, Spring, Tx};
use serde_json::json;

use crate::icons;
use crate::shell::ui_state::{with_ui, with_ui_mut};
use crate::state::AppState;
use crate::theme::{hex, rgba, ts};

pub fn settings_open() -> bool {
    with_ui(|u| u.gm_settings_open)
}

pub fn close_settings() {
    with_ui_mut(|u| {
        u.gm_settings_open = false;
    });
}

fn toast_island(s: &mut AppState, title: &str, status: &str, description: Option<&str>) {
    // `s.toast` is consumed by `island_bridges` (Dynamic Island toast) or `ui::toast_host` fallback,
    // so a single toast renders in either wiring without duplicates.
    let msg = match description {
        Some(d) if !d.is_empty() => format!("{title} · {d}"),
        _ => title.to_string(),
    };
    s.toast(status, msg);
}

fn manual_toggle(s: &mut AppState, on: bool, tx: &mut Tx) {
    if with_ui(|u| u.gm_saving) {
        return;
    }
    let value = if on { "regular" } else { "default" };
    with_ui_mut(|u| {
        u.gm_saving = true;
        u.gm_saving_until = u.now + 3.0;
        u.gm_preset = value.to_string();
        u.gm_last_status_poll = u.now;
        u.gm_preset_hold_until = u.now + 2.0;
    });
    // 清掉点击前已落地的状态查询缓存，避免旧 effective_preset 把乐观状态拨回。
    s.query_results.remove("shell.gm_status");
    tx.animated();
    crate::api::spawn_call("shell.gm_set_preset", "game_mode_set_preset", json!({ "preset": value }));
    if on {
        toast_island(s, "已开启游戏模式", "blue", Some("压制后台进程（常规）"));
    } else {
        toast_island(s, "已关闭游戏模式", "info", None);
    }
}

pub fn on_effective_changed(preset: &str, now: f64) {
    with_ui_mut(|u| {
        // 保存中或点击后的短暂保护窗内，忽略与乐观值冲突的旧事件（可能由点击前入队的广播延迟送达）。
        if u.gm_saving || now < u.gm_preset_hold_until {
            if u.gm_preset != preset {
                return;
            }
        }
        u.gm_preset = preset.to_string();
    });
}

fn auto_toggle(s: &mut AppState, on: bool, tx: &mut Tx) {
    if with_ui(|u| u.gm_saving) {
        return;
    }
    let value = if on { "regular" } else { "default" };
    with_ui_mut(|u| {
        u.gm_saving = true;
        u.gm_saving_until = u.now + 3.0;
        u.gm_auto_on = on;
    });
    tx.animated();
    crate::api::spawn_call("shell.gm_set_auto", "game_mode_set_auto_preset", json!({ "preset": value }));
    if on {
        toast_island(s, "已开启启动时自动打开", "blue", Some("游戏启动时自动打开已更新"));
    } else {
        toast_island(s, "已关闭启动时自动打开", "info", Some("游戏启动时自动打开已更新"));
    }
}

fn toggle_settings() {
    let next = with_ui_mut(|u| {
        u.gm_settings_open = !u.gm_settings_open;
        u.gm_settings_open
    });
    if next {
        crate::api::spawn_call("shell.gm_config", "game_mode_get_config", json!({}));
    }
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;

    // Watchdog: `gm_saving` is only cleared by the tagged result of `shell.gm_set_preset` /
    // `shell.gm_set_auto`. If that result never lands, `manual_toggle`/`auto_toggle` keep
    // early-returning and the switch looks dead — clear it and re-sync from the backend instead.
    let stale_saving = with_ui(|u| u.gm_saving && u.gm_saving_until > 0.0 && u.now >= u.gm_saving_until);
    if stale_saving {
        with_ui_mut(|u| {
            u.gm_saving = false;
            u.gm_saving_until = 0.0;
            u.gm_preset_hold_until = 0.0;
        });
        crate::api::spawn_call("shell.gm_status", "game_mode_get_status", json!({}));
        crate::api::spawn_call("shell.gm_config", "game_mode_get_config", json!({}));
        changed = true;
    }

    if let Some(res) = s.take_query("shell.gm_status") {
        if let Ok(v) = res {
            if let Some(p) = v.get("effective_preset").and_then(|x| x.as_str()) {
                changed |= with_ui_mut(|u| {
                    if u.gm_saving || (u.now < u.gm_preset_hold_until && u.gm_preset != p) {
                        return false;
                    }
                    if u.gm_preset != p {
                        u.gm_preset = p.to_string();
                        true
                    } else {
                        false
                    }
                });
            }
        }
    }

    if let Some(res) = s.take_query("shell.gm_config") {
        if let Ok(v) = res {
            let auto_on = v.get("auto_preset").and_then(|x| x.as_str()).unwrap_or("default") != "default";
            changed |= with_ui_mut(|u| {
                if u.gm_saving {
                    return false;
                }
                if u.gm_auto_on != auto_on {
                    u.gm_auto_on = auto_on;
                    true
                } else {
                    false
                }
            });
        }
    }

    if let Some(res) = s.take_query("shell.gm_set_preset") {
        with_ui_mut(|u| {
            u.gm_saving = false;
            u.gm_saving_until = 0.0;
            u.gm_last_status_poll = u.now;
            if res.is_err() {
                u.gm_preset_hold_until = 0.0;
            }
        });
        if let Err(e) = res {
            s.toast("error", format!("切换游戏模式失败: {e}"));
            crate::api::spawn_call("shell.gm_status", "game_mode_get_status", json!({}));
        }
        changed = true;
    }

    if let Some(res) = s.take_query("shell.gm_set_auto") {
        with_ui_mut(|u| {
            u.gm_saving = false;
            u.gm_saving_until = 0.0;
        });
        if let Err(e) = res {
            s.toast("error", format!("设置自动打开失败: {e}"));
            crate::api::spawn_call("shell.gm_config", "game_mode_get_config", json!({}));
        }
        changed = true;
    }

    // Periodic fallback status sync (backend also emits `game-mode-effective-changed`).
    let need_poll = with_ui(|u| !u.gm_saving && now - u.gm_last_status_poll >= 5.0);
    if need_poll {
        with_ui_mut(|u| {
            u.gm_last_status_poll = now;
        });
        crate::api::spawn_call("shell.gm_status", "game_mode_get_status", json!({}));
    }

    if changed {
        // Poll/query-driven commits otherwise become Unprompted and snap switch `.offset` slides.
        tx.animated();
    }
    changed
}

pub fn view(s: &AppState) -> El {
    let pal = s.pal();
    let dark = pal.dark;
    let glass_on = s.glass_on;

    let preset = with_ui(|u| u.gm_preset.clone());
    let is_on = preset != "default";
    let (settings_open, auto_on) = with_ui(|u| (u.gm_settings_open, u.gm_auto_on));

    let track_bg = if glass_on {
        if dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.25) }
    } else if dark {
        hex(0x111111)
    } else {
        hex(0xFFFFFF)
    };
    let border_color = if glass_on {
        if dark { rgba(255, 255, 255, 0.5) } else { rgba(255, 255, 255, 0.8) }
    } else if dark {
        hex(0x333333)
    } else {
        hex(0xE2E8F0)
    };

    let label_color = if dark { hex(0xFFFFFF) } else { hex(0x2D3748) };
    let gear_color = if dark { hex(0xCBD5E0) } else { hex(0x718096) };
    let gear_hover_fg = if dark { hex(0xEDF2F7) } else { hex(0x2D3748) };
    let gear_hover_bg = if dark { hex(0x2D3748) } else { hex(0xEDF2F7) };

    let mut track = row()
        .key("game-mode-pill")
        .h(crate::shell::TITLE_PILL_H)
        .px(12.0)
        .py(5.0)
        .gap(8.0)
        .radius(999.0)
        .items_center()
        .fill(track_bg)
        .motion(Spring::new(0.45, 0.0));

    if !glass_on {
        track = track.border(1.0, border_color);
    }
    if glass_on {
        track = track.backdrop_blur(BackdropBlur::new(s.glass_blur.max(1.0)).saturate(1.3));
    }

    track = track
        .child(text("游戏模式").font(ts(12.0, 500.0)).color(label_color))
        .child(crate::ui::theme_switch_sized(
            "gm-manual-switch",
            crate::ui::ThemeSwitchSize::Sm,
            is_on,
            s,
            |s: &mut AppState, on: bool, tx: &mut Tx| manual_toggle(s, on, tx),
        ))
        .child(
            row()
                .size(26.0, 26.0)
                .radius(999.0)
                .ml(2.0)
                .center()
                .fill(Color::TRANSPARENT)
                .hover_fill(gear_hover_bg)
                .hover_group_pointer()
                .on_press(|_s: &mut AppState, _tx: &mut Tx| toggle_settings())
                .child(icon(&icons::LuSettings, 14.0).color(gear_color).group_color(gear_hover_fg)),
        );
    if glass_on {
        track = track.child(crate::glass::glow_border_overlay_round(999.0, crate::glass::glow_ring_color(&s.pal()), 1.5));
    }

    let mut root = col().self_start().child(track);

    if settings_open {
        let scrim = crate::ui::popover_backdrop()
            .fill(rgba(0, 0, 0, 0.0))
            .anchored_backdrop("game-mode-pill")
            .on_press(|_s: &mut AppState, _tx: &mut Tx| close_settings());

        let popup_bg = if glass_on {
            if dark { rgba(0, 0, 0, 0.25) } else { rgba(255, 255, 255, 0.25) }
        } else if dark {
            hex(0x111111)
        } else {
            hex(0xFFFFFF)
        };
        let popup_border = border_color;

        let popup_body = row()
            .w_full()
            .justify_between()
            .px(20.0)
            .py(16.0)
            .gap(16.0)
            .items_center()
            .child(text("游戏启动时自动打开").font(ts(14.0, 400.0)).color(label_color))
            .child(crate::ui::theme_switch_sized(
                "gm-auto-switch",
                crate::ui::ThemeSwitchSize::Md,
                auto_on,
                s,
                |s: &mut AppState, on: bool, tx: &mut Tx| auto_toggle(s, on, tx),
            ));

        let mut popup_card = col()
            .min_w(260.0)
            .radius(8.0)
            .continuous_corners()
            .fill(popup_bg)
            .box_shadow(Shadow { x: 0.0, y: 10.0, blur: 15.0, spread: -3.0, color: rgba(0, 0, 0, 0.10), inset: false })
            .box_shadow(Shadow { x: 0.0, y: 4.0, blur: 6.0, spread: -2.0, color: rgba(0, 0, 0, 0.05), inset: false })
            .child(popup_body);

        if glass_on {
            popup_card = popup_card
                .backdrop_blur(BackdropBlur::new(s.glass_blur.max(1.0)).saturate(1.3))
                .child(crate::glass::glow_border_overlay(8.0, crate::glass::glow_ring_color(&s.pal()), 1.5));
        } else {
            popup_card = popup_card.border(1.0, popup_border);
        }

        let popup = popup_card
            .anchored_fit("game-mode-pill", Side::Bottom, Align::End, 8.0)
            .anchored_round()
            .raise();

        root = root.child(scrim).child(popup);
    }

    root
}
