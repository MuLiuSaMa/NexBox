//! 1:1 ports of `ImportantAnnouncementModal.tsx`, `StarPromptModal.tsx`, and startup-ad check (`hooks/use-ads.ts`).

use std::sync::{OnceLock, RwLock};

use rune::{col, el, row, text, Color, El, Shadow, SurfaceFit, Tx};
use serde_json::{json, Value};

use crate::i18n::t;
use crate::shell::modal_kit::{base_btn, liquid_glass_btn, modal_layer};
use crate::shell::ui_state::{with_ui, with_ui_mut};
use crate::state::AppState;
use crate::theme::{hex, rgba, ts};

const STAR_KEY: &str = "nexbox_star_prompt";
const ANN_CONFIRMED_KEY: &str = "nexbox_confirmed_announcements";
const LATER_COOLDOWN_MS: i64 = 7 * 24 * 60 * 60 * 1000;
const REPO_URL: &str = "https://github.com/MuLiuSaMa/NexBox";

fn splash_ads_cell() -> &'static RwLock<Value> {
    static CELL: OnceLock<RwLock<Value>> = OnceLock::new();
    CELL.get_or_init(|| RwLock::new(Value::Array(Vec::new())))
}

/// Fetched splash ad items (for `comp/ad.rs` / main session if needed).
pub fn splash_ads() -> Value {
    splash_ads_cell().read().map(|v| v.clone()).unwrap_or_else(|_| Value::Array(Vec::new()))
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn read_confirmed_keys() -> Vec<String> {
    if let Some(s) = crate::api::read_setting::<String>(ANN_CONFIRMED_KEY) {
        if let Ok(v) = serde_json::from_str::<Vec<String>>(&s) {
            return v;
        }
    }
    crate::api::read_setting::<Vec<String>>(ANN_CONFIRMED_KEY).unwrap_or_default()
}

fn write_confirmed_keys(keys: &[String]) {
    if let Ok(s) = serde_json::to_string(keys) {
        crate::api::write_setting(ANN_CONFIRMED_KEY, &s);
    }
}

fn announcement_key(a: &Value) -> String {
    let title = a.get("title").and_then(|v| v.as_str()).unwrap_or("");
    let time = a.get("create_time").and_then(|v| v.as_str()).unwrap_or("");
    format!("{title}_{time}")
}

fn mark_star(action: &str) {
    let payload = json!({ "action": action, "at": now_ms() }).to_string();
    crate::api::write_setting(STAR_KEY, &payload);
}

fn star_prompt_due() -> bool {
    if let Ok(store) = crate::api::ctx().store("settings.json") {
        if let Some(raw) = store.get(STAR_KEY) {
            let parsed: Option<Value> = match raw {
                Value::String(s) if !s.is_empty() => serde_json::from_str::<Value>(&s).ok(),
                Value::Object(_) => Some(raw),
                _ => None,
            };
            if let Some(rec) = parsed {
                let action = rec.get("action").and_then(|v| v.as_str()).unwrap_or("");
                if action == "done" {
                    return false;
                }
                if action == "later" {
                    let at = rec.get("at").and_then(|v| v.as_i64()).unwrap_or(0);
                    if now_ms() - at < LATER_COOLDOWN_MS {
                        return false;
                    }
                }
            }
        }
    }
    true
}

fn confirm_important(s: &mut AppState) {
    let current = with_ui_mut(|u| {
        let c = u.ann_showing.take();
        u.ann_pending = None;
        c
    });
    if let Some(ann) = current {
        let mut keys = read_confirmed_keys();
        let k = announcement_key(&ann);
        if !keys.contains(&k) {
            keys.push(k);
        }
        write_confirmed_keys(&keys);
    }
    if s.global_modal.as_deref() == Some("important-announcement") {
        s.global_modal = None;
    }
}

fn star_ok(s: &mut AppState) {
    if s.global_modal.as_deref() == Some("star-prompt") {
        s.global_modal = None;
    }
    with_ui_mut(|u| {
        u.star_eligible = false;
    });
    mark_star("done");
    crate::api::call_bg("open_system_browser", json!({ "url": REPO_URL }));
}

fn star_later(s: &mut AppState) {
    if s.global_modal.as_deref() == Some("star-prompt") {
        s.global_modal = None;
    }
    with_ui_mut(|u| {
        u.star_eligible = false;
    });
    mark_star("later");
}

pub fn poll(s: &mut AppState, now: f64, startup_complete: bool) -> bool {
    let mut changed = false;
    let store_build = s.ctx.store_build();

    // 1) Important announcement: check 1500ms after mount (`setTimeout(..., 1500)`).
    let do_ann_fetch = with_ui_mut(|u| {
        if u.ann_scheduled_at < 0.0 {
            u.ann_scheduled_at = now + 1.5;
            return false;
        }
        if !u.ann_requested && now >= u.ann_scheduled_at {
            u.ann_requested = true;
            return true;
        }
        false
    });
    if do_ann_fetch {
        crate::api::spawn_call("shell.announcements", "get_announcements", json!({}));
    }

    if let Some(res) = s.take_query("shell.announcements") {
        with_ui_mut(|u| u.ann_checked = true);
        if let Ok(v) = res {
            let confirmed = read_confirmed_keys();
            let found = v
                .get("announce_list")
                .and_then(|a| a.as_array())
                .and_then(|arr| {
                    arr.iter()
                        .find(|a| {
                            a.get("important").and_then(|b| b.as_bool()).unwrap_or(false)
                                && !confirmed.contains(&announcement_key(a))
                        })
                        .cloned()
                });
            if found.is_some() {
                with_ui_mut(|u| {
                    u.ann_pending = found;
                });
                changed = true;
            }
        }
    }

    // If external code opened "important-announcement" directly, make sure we have content.
    if s.global_modal.as_deref() == Some("important-announcement") {
        let need_content = with_ui(|u| u.ann_showing.is_none());
        if need_content {
            let pending = with_ui_mut(|u| {
                u.ann_showing = u.ann_pending.clone();
                u.ann_pending.clone()
            });
            if pending.is_none() {
                // Nothing to show; release modal slot.
                s.global_modal = None;
            }
        }
    }

    // 2) Star prompt eligibility check (immediate, no delay like React).
    let check_star = with_ui_mut(|u| {
        if !u.star_checked {
            u.star_checked = true;
            true
        } else {
            false
        }
    });
    if check_star {
        let due = star_prompt_due();
        with_ui_mut(|u| {
            u.star_eligible = due;
        });
        changed = true;
    }

    // 3) Startup ads: `get_ads` once after splash completes (`hooks/use-ads.ts`).
    if startup_complete && !store_build {
        let do_ads = with_ui_mut(|u| {
            if !u.ads_requested {
                u.ads_requested = true;
                true
            } else {
                false
            }
        });
        if do_ads {
            crate::api::spawn_call("shell.get_ads", "get_ads", json!({}));
        }
    }

    if let Some(res) = s.take_query("shell.get_ads") {
        if let Ok(v) = res {
            let splash_items: Vec<Value> = v
                .get("splash")
                .and_then(|a| a.as_array())
                .map(|arr| {
                    arr.iter()
                        .filter(|it| {
                            it.get("image")
                                .and_then(|x| x.as_str())
                                .map(|s| !s.trim().is_empty())
                                .unwrap_or(false)
                        })
                        .cloned()
                        .collect()
                })
                .unwrap_or_default();

            if let Ok(mut cell) = splash_ads_cell().write() {
                *cell = Value::Array(splash_items.clone());
            }
            crate::api::emit("nexbox:splash-ads", v.clone());

            let non_empty = !splash_items.is_empty();
            with_ui_mut(|u| {
                u.ads_splash = splash_items;
                u.ads_result_ready = true;
                u.ads_ready_for_show = non_empty;
            });
            changed = true;
        } else {
            with_ui_mut(|u| {
                u.ads_result_ready = true;
                u.ads_ready_for_show = false;
            });
        }
    }

    // 4) Global modal mutex arbitration (`s.global_modal`). Priority: important > startup-ad > star-prompt.
    //    Each queued item is promoted once `global_modal` becomes free so no prompt is dropped.
    let current_global = s.global_modal.clone();

    // Startup-ad watchdog: if comp::ad::startup_ad_overlay is not rendering this modal, release slot.
    if current_global.as_deref() == Some("startup-ad") {
        let (since, overlay_present) = with_ui(|u| (u.startup_ad_since, u.startup_ad_overlay_present));
        if since > 0.0 && now - since > 2.0 && !overlay_present {
            s.global_modal = None;
            with_ui_mut(|u| {
                u.ads_ready_for_show = false;
                u.startup_ad_since = 0.0;
            });
        }
    } else {
        with_ui_mut(|u| {
            u.startup_ad_since = 0.0;
        });
    }

    let slot_free = s.global_modal.is_none();
    if slot_free {
        // Important announcement first.
        let promote_ann = with_ui_mut(|u| {
            if u.ann_pending.is_some() {
                u.ann_showing = u.ann_pending.take();
                true
            } else {
                false
            }
        });
        if promote_ann {
            s.global_modal = Some("important-announcement".to_string());
            return changed;
        }

        // Startup ad once splash done (and brief grace window so get_ads can arrive before star prompt).
        if startup_complete && !store_build {
            let promote_ad = with_ui_mut(|u| {
                if u.ads_ready_for_show {
                    u.ads_ready_for_show = false;
                    u.startup_ad_since = now;
                    true
                } else {
                    false
                }
            });
            if promote_ad {
                s.global_modal = Some("startup-ad".to_string());
                return changed;
            }

            // Grace window 1.5s after ads requested for network fetch before star prompt pops.
            let ads_still_loading = with_ui(|u| !u.ads_result_ready && u.ads_requested);
            let grace_until = with_ui_mut(|u| {
                if u.star_wait_until == 0.0 {
                    u.star_wait_until = now + 1.5;
                }
                u.star_wait_until
            });
            if !ads_still_loading || now >= grace_until {
                let promote_star = with_ui(|u| u.star_eligible);
                if promote_star {
                    s.global_modal = Some("star-prompt".to_string());
                    with_ui_mut(|u| {
                        u.star_eligible = false;
                    });
                }
            }
        }
    }

    changed
}

pub fn important_announcement_view(s: &AppState) -> Option<El> {
    if s.global_modal.as_deref() != Some("important-announcement") {
        return None;
    }
    let ann = with_ui(|u| u.ann_showing.clone().or_else(|| u.ann_pending.clone()))?;
    let pal = s.pal();
    let dark = pal.dark;

    let label_color = if dark { hex(0xFFFFFF) } else { hex(0x2D3748) };
    let sub_label_color = if dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let modal_bg = if dark { hex(0x1A1A1A) } else { hex(0xFFFFFF) };
    let modal_border = if dark { hex(0x333333) } else { hex(0xE2E8F0) };

    let title = ann.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let content = ann.get("content").and_then(|v| v.as_str()).unwrap_or("").to_string();
    let create_time = ann.get("create_time").and_then(|v| v.as_str()).unwrap_or("").to_string();

    let badge_bg = if dark { rgba(254, 178, 178, 0.16) } else { hex(0xFED7D7) };
    let badge_fg = if dark { hex(0xFEB2B2) } else { hex(0x822727) };

    let header = col()
        .w_full()
        .px(24.0)
        .py(16.0)
        .items_start()
        .gap(4.0)
        .child(
            row()
                .items_center()
                .gap(8.0)
                .child(text(t("home.importantAnnouncement")).font(ts(20.0, 600.0)).color(label_color))
                .child(
                    row()
                        .px(4.0)
                        .py(1.0)
                        .radius(4.0).continuous_corners()
                        .fill(badge_bg)
                        .child(text(t("home.important").to_uppercase()).font(ts(12.0, 700.0)).color(badge_fg)),
                ),
        )
        .child(text(create_time).font(ts(14.0, 400.0)).color(sub_label_color));

    let body = col()
        .w_full()
        .px(24.0)
        .py(8.0)
        .items_start()
        .gap(12.0)
        .child(text(title).font(ts(18.0, 700.0)).color(label_color).wrap())
        .child(text(content).font(ts(16.0, 400.0)).color(sub_label_color).wrap());

    let footer = row()
        .w_full()
        .px(24.0)
        .py(16.0)
        .justify_end()
        .child(liquid_glass_btn(
            &t("home.confirmAnnouncement"),
            None,
            false,
            false,
            0.0,
            s,
            |s: &mut AppState, _tx: &mut Tx| confirm_important(s),
        ));

    let card = col()
        .w(448.0)
        .max_w_frac(0.92)
        .max_h_frac(0.88)
        .radius(48.0)
        .continuous_corners()
        .fill(modal_bg)
        .border(1.0, modal_border)
        .box_shadow(crate::shell::modal_kit::modal_shadow())
        .child(header)
        .child(body)
        .child(footer);

    let blur_sigma = if s.glass_on { s.glass_blur.max(1.0) } else { 10.0 };
    // closeOnOverlayClick={false} closeOnEsc={false}: noop dismiss callback consumes Esc.
    Some(modal_layer(card, false, rgba(0, 0, 0, 0.48), blur_sigma, |_s: &mut AppState, _tx: &mut Tx| {}))
}

pub fn star_prompt_view(s: &AppState) -> Option<El> {
    if s.global_modal.as_deref() != Some("star-prompt") {
        return None;
    }
    let pal = s.pal();
    let dark = pal.dark;

    let modal_bg = if dark { hex(0x1A1A1A) } else { hex(0xFFFFFF) };
    let modal_border = if dark { hex(0x333333) } else { hex(0xE2E8F0) };
    let title_color = if dark { hex(0xFFFFFF) } else { hex(0x1A202C) }; // gray.800 / #ffffff
    let sub_color = if dark { rgba(255, 255, 255, 0.7) } else { hex(0x718096) }; // whiteAlpha.700 / gray.500
    let hover_bg = if dark { rgba(255, 255, 255, 0.08) } else { hex(0xEDF2F7) };

    let star_img: El = if let Some(px) = crate::images::ImgCache::global().and_then(|c| {
        let raw = include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/Star.webp")) as &[u8];
        c.bytes("star-prompt-star", &raw[..], 600.0)
    }) {
        el()
            .w_full()
            .aspect_ratio(945.0 / 709.0)
            .pixels_fit(&px, SurfaceFit::Fit)
            .inert()
    } else {
        el().w_full().h(288.0).fill(if dark { rgba(255, 255, 255, 0.04) } else { rgba(0, 0, 0, 0.04) })
    };

    let body = col()
        .w_full()
        .child(star_img)
        .child(
            col()
                .w_full()
                .px(20.0)
                .pt(16.0)
                .pb(8.0)
                .items_center()
                .gap(4.0)
                .child(text("为我们的开源项目点一个Star叭 qwq").font(ts(18.0, 700.0)).color(title_color))
                .child(
                    text("新境盒持续免费开源，这一个星标对我滴帮助很大。")
                        .font(ts(14.0, 400.0))
                        .color(sub_color)
                        .align(rune::Align::Center)
                        .wrap(),
                ),
        );

    let later_btn = base_btn(
        "算惹吧...",
        40.0,
        16.0,
        16.0,
        if s.glass_on { Color::TRANSPARENT } else { pal.solid_gray_bg() },
        if s.glass_on { hover_bg } else { pal.solid_gray_hover() },
        title_color,
    )
        .on_press(|s: &mut AppState, _tx: &mut Tx| star_later(s));
    let ok_btn = crate::shell::modal_kit::base_btn(
        "好滴~",
        40.0,
        16.0,
        16.0,
        pal.accent,
        crate::shell::modal_kit::scale_rgb(pal.accent, 0.88),
        Color::WHITE,
    )
    .on_press(|s: &mut AppState, _tx: &mut Tx| star_ok(s));

    let footer = row()
        .w_full()
        .px(24.0)
        .py(16.0)
        .justify_end()
        .items_center()
        .gap(12.0)
        .child(later_btn)
        .child(ok_btn);

    let card = col()
        .w(384.0)
        .max_w_frac(0.92)
        .radius(48.0)
        .continuous_corners()
        .fill(modal_bg)
        .border(1.0, modal_border)
        .box_shadow(Shadow { x: 0.0, y: 24.0, blur: 60.0, spread: 0.0, color: rgba(0, 0, 0, 0.3), inset: false })
        .clip_rounded(48.0)
        .child(body)
        .child(footer);

    let blur_sigma = if s.glass_on { s.glass_blur.max(1.0) } else { 10.0 };
    Some(modal_layer(card, true, rgba(0, 0, 0, 0.48), blur_sigma, |s: &mut AppState, _tx: &mut Tx| {
        star_later(s);
    }))
}
