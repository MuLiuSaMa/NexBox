//! 1:1 port of `src/components/ui/main-layout.tsx` + `contexts/background-context.tsx` +
//! `components/ui/MRBackground.tsx` visual equivalent and global overlay host.
//!
//! Z-order matches React (`background` z0 -> `#app-main-scroll` z1 -> `Sidebar` z40 -> `TitleBar` z999
//! -> global modals -> DynamicIslandHost -> toasts -> CloseConfirmDialog z9999 -> Splash z9999).

use std::time::Duration;

use rune::{col, el, Color, Cx, ElementShader, El, KeyEvent, ScrollSpec, ShaderSpec, SurfaceFit, Tx};
use serde_json::{json, Value};

use crate::shell::ui_state::{
    reload_settings_from_store, with_ui, with_ui_mut, BgLayer,
};
use crate::state::AppState;
use crate::theme::hex;

use super::{close_dialog, game_mode_switch, global_search, prompt_modals, sidebar, splash, title_bar, update_modal};

pub(crate) const PRESET_PATHS: [&str; 4] = [
    "/backgrounds/preset1.webp",
    "/backgrounds/preset2.webp",
    "/backgrounds/preset3.webp",
    "/backgrounds/preset4.webp",
];

const STARTUP_PAGE_VALUES: &[&str] = &[
    "/", "/hardware", "/builtin-tools", "/optimization", "/system-optimizer",
    "/music", "/delta-force", "/steam", "/epic-free", "/custom", "/settings",
];

pub fn splash_ads() -> Value {
    prompt_modals::splash_ads()
}

pub fn set_immersive_fullscreen(s: &mut AppState, on: bool) {
    with_ui_mut(|u| {
        u.page_fs = on;
    });
    // Local UI event (React `window.dispatchEvent`); dispatching synchronously avoids a
    // backend round-trip that forced an extra full rebuild on the next poll.
    s.dispatch_event("immersive-page-fullscreen", &Value::Bool(on));
}

pub fn is_immersive_fullscreen() -> bool {
    with_ui(|u| u.page_fs)
}

pub fn check_update_manual(s: &mut AppState) {
    update_modal::manual_check(s);
}

pub fn set_auto_update(s: &mut AppState, enabled: bool) {
    update_modal::set_auto_update(s, enabled);
}

pub fn auto_update_enabled() -> bool {
    update_modal::auto_update_enabled()
}

pub fn open_update_modal(s: &mut AppState) {
    update_modal::open_modal(s);
}

fn init_shell_once(s: &mut AppState, now: f64) {
    let store_build = s.ctx.store_build();

    // First-launch background defaults (`background-context.tsx` lines 323-335).
    let has_launched = crate::api::read_setting::<bool>("has-launched").unwrap_or(false);
    if !has_launched {
        crate::api::write_setting("background-mode", &"preset");
        crate::api::write_setting("active-preset-index", &0i64);
        crate::api::write_setting("carousel-enabled", &true);
        crate::api::write_setting("has-launched", &true);
    }

    with_ui_mut(|u| {
        u.inited = true;
        reload_settings_from_store(u, now, store_build);
        u.carousel_next_at = now + u.carousel_interval.max(1.0) as f64;
        u.ann_scheduled_at = now + 1.5;
        u.last_settings_sync = now;
    });

    let cb = with_ui(|u| u.close_behavior.clone());
    nexbox_lib::tray::set_close_behavior(cb);

    s.pages.advanced.island_external_enabled = crate::shell::splash::read_island_enabled_setting();

    // Register backend / cross-page event listeners once on AppState.
    let listeners_registered = with_ui(|u| u.listeners_registered);
    if !listeners_registered {
        register_listeners(s);
        with_ui_mut(|u| {
            u.listeners_registered = true;
        });
    }
}

static DEFERRED_HOTKEY_SYNC: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn register_listeners(s: &mut AppState) {
    s.listen("update-download-finished", |s: &mut AppState, p: &Value| {
        update_modal::handle_external_download_event(s, p);
    });

    s.listen("media-keys-enabled-changed", |s: &mut AppState, p: &Value| {
        if let Some(en) = p.get("enabled").and_then(Value::as_bool) {
            s.pages.advanced.media_keys_enabled = en;
            s.pages.music.music.media_keys_enabled = en;
            crate::api::write_setting("nexbox_media_keys_enabled", &en);
        }
    });

    s.listen("island:setting-changed", |s: &mut AppState, p: &Value| {
        if let Some(en) = p.get("enabled").and_then(Value::as_bool) {
            s.pages.advanced.island_external_enabled = en;
        }
    });

    s.listen("game-mode-config-changed", |_s: &mut AppState, p: &Value| {
        let auto_on = p.get("auto_preset").and_then(Value::as_str).unwrap_or("default") != "default";
        with_ui_mut(|u| {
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
    });

    s.listen("crosshair-status-changed", |s: &mut AppState, p: &Value| {
        if p.get("fromSettingsUpdate").and_then(|v| v.as_bool()) == Some(true)
            && s.pages.crosshair.pending_updates.is_empty()
        {
            s.pages.crosshair.applied_preset_id = None;
        }
    });

    s.listen("hotkeys-changed", |s: &mut AppState, p: &Value| {
        let kind = p.get("kind").and_then(Value::as_str).unwrap_or("");
        let enabled = p.get("enabled").and_then(Value::as_bool);
        let shortcut = p.get("shortcut").and_then(Value::as_str);
        match kind {
            "overlay" => {
                if let Some(sc) = shortcut {
                    s.pages.overlay_panel.overlay_hotkey = sc.to_string();
                }
            }
            "crosshair" => {
                if s.pages.crosshair.pending_hotkey.is_none() {
                    if let Some(sc) = shortcut {
                        s.pages.crosshair.crosshair_hotkey = sc.to_string();
                    }
                }
            }
            "filter" => {
                if let Some(sc) = shortcut {
                    s.pages.display_filter.filter_hotkey = sc.to_string();
                }
            }
            "autoclicker" => {
                let ac = &mut s.pages.auto_clicker;
                if ac.pending_hotkey.is_none() {
                    if let Some(sc) = shortcut {
                        ac.hotkey = sc.to_string();
                    }
                }
                if let Some(en) = enabled {
                    if ac.hotkey_enabled == ac.committed_hotkey_enabled {
                        ac.hotkey_enabled = en;
                        ac.committed_hotkey_enabled = en;
                    }
                }
            }
            "lyrics_btn" => {
                if let Some(sc) = shortcut {
                    crate::pages::music::desktop_lyrics_settings::sync_external_hotkey(sc);
                }
            }
            _ => {}
        }
        if crate::comp::recorders::any_recording() {
            DEFERRED_HOTKEY_SYNC.store(true, std::sync::atomic::Ordering::Relaxed);
        } else {
            s.pages.settings.hotkeys.inited = false;
        }
    });
    s.listen("download-progress", |_s: &mut AppState, p: &Value| {
        let prog = p.get("progress").and_then(|v| v.as_f64()).unwrap_or(0.0) as f32;
        with_ui_mut(|u| {
            u.upd_target_progress = prog.clamp(0.0, 100.0);
            u.upd_dirty = true;
        });
    });

    s.listen("game-mode-effective-changed", |s: &mut AppState, p: &Value| {
        if let Some(preset) = p.as_str() {
            game_mode_switch::on_effective_changed(preset, s.now);
        }
    });

    s.listen("check-update", |s: &mut AppState, _p: &Value| {
        update_modal::handle_check_update_event(s);
    });

    s.listen("immersive-page-fullscreen", |_s: &mut AppState, p: &Value| {
        if let Some(b) = p.as_bool() {
            with_ui_mut(|u| {
                u.page_fs = b;
            });
        }
    });

    s.listen("window-visibility-changed", |_s: &mut AppState, p: &Value| {
        if let Some(visible) = p.as_bool() {
            with_ui_mut(|u| {
                if let Some((_, player)) = &u.video_player {
                    if visible {
                        if u.video_paused_by_hide {
                            player.play();
                            u.video_paused_by_hide = false;
                        }
                    } else {
                        player.pause();
                        u.video_paused_by_hide = true;
                    }
                }
            });
        }
    });

    s.listen("close-behavior-changed", |s: &mut AppState, p: &Value| {
        if let Some(b) = p.as_str() {
            if matches!(b, "ask" | "close" | "minimize") {
                let b = b.to_string();
                nexbox_lib::tray::set_close_behavior(b.clone());
                s.pages.settings.general.close_behavior = b.clone();
                with_ui_mut(|u| {
                    u.close_behavior = b;
                });
            }
        }
    });

    s.listen("nav-position-changed", |_s: &mut AppState, p: &Value| {
        if let Some(v) = p.as_str() {
            let pos = if v == "top" { "top".to_string() } else { "left".to_string() };
            with_ui_mut(|u| {
                u.nav_position = pos;
            });
        }
    });

    s.listen("sidebar-show-label-changed", |_s: &mut AppState, p: &Value| {
        if let Some(b) = p.as_bool() {
            with_ui_mut(|u| {
                u.show_label = b;
            });
        }
    });

    s.listen("search-bar-setting-changed", |_s: &mut AppState, p: &Value| {
        if let Some(b) = p.as_bool() {
            with_ui_mut(|u| {
                u.search_bar_visible = b;
            });
        }
    });

    s.listen("game-mode-setting-changed", |_s: &mut AppState, p: &Value| {
        if let Some(b) = p.as_bool() {
            with_ui_mut(|u| {
                u.game_mode_visible = b;
            });
        }
    });

    s.listen("nav-visibility-changed", |s: &mut AppState, p: &Value| {
        if let Some(path) = p.get("path").and_then(|v| v.as_str()) {
            let visible = p.get("visible").and_then(|v| v.as_bool()).unwrap_or(true);
            let path_s = path.to_string();
            with_ui_mut(|u| {
                u.nav_visibility.insert(path_s, visible);
            });
            sidebar::retarget_for_layout(s);
        }
    });

    s.listen("nav-order-changed", |_s: &mut AppState, _p: &Value| {
        with_ui_mut(|u| {
            u.last_settings_sync = -100.0;
        });
    });

    s.listen("custom-bg-images-changed", |_s: &mut AppState, _p: &Value| {
        with_ui_mut(|u| {
            u.bg_imgs_dirty = true;
            u.last_settings_sync = -100.0;
        });
    });

    s.listen("auto-update-setting-changed", |s: &mut AppState, p: &Value| {
        if let Some(b) = p.as_bool() {
            if b != update_modal::auto_update_enabled() {
                update_modal::set_auto_update(s, b);
            }
        }
    });
}

fn preset_pixels(index: usize, size_pt: f32) -> Option<rune::Pixels> {
    let cache = crate::images::ImgCache::global()?;
    let (key, raw): (&str, &[u8]) = match index % 4 {
        0 => ("bg-preset-1", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/backgrounds/preset1.webp")) as &[u8]),
        1 => ("bg-preset-2", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/backgrounds/preset2.webp")) as &[u8]),
        2 => ("bg-preset-3", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/backgrounds/preset3.webp")) as &[u8]),
        _ => ("bg-preset-4", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/backgrounds/preset4.webp")) as &[u8]),
    };
    cache.bytes(key, &raw[..], size_pt)
}

fn wallpaper_pixels(src: &str) -> Option<rune::Pixels> {
    // 640pt 在 100% / 150% / 200% DPI 下分别解码为 1280 / 1920 / 2560px，刚好 1:1 覆盖约 1245pt 宽的窗口；
    // 之前 1280pt 在 150% DPI 下会被放大成 3840×2160（31.64MB RGBA + 42MB GPU 图集），纯属过度解码。
    for (i, p) in PRESET_PATHS.iter().enumerate() {
        if *p == src {
            return preset_pixels(i, 640.0);
        }
    }
    crate::images::ImgCache::global().and_then(|c| c.resolve(src, 640.0))
}

fn desired_wallpaper_src(u: &crate::shell::ui_state::ShellUiState) -> Option<std::sync::Arc<str>> {
    match u.bg_mode.as_str() {
        "preset" => {
            if PRESET_PATHS.is_empty() {
                None
            } else {
                Some(std::sync::Arc::from(PRESET_PATHS[u.preset_idx_runtime % PRESET_PATHS.len()]))
            }
        }
        "image" => {
            if u.custom_bg_images.is_empty() {
                None
            } else {
                u.custom_bg_images.get(u.bg_idx_runtime % u.custom_bg_images.len()).cloned()
            }
        }
        _ => None,
    }
}

fn apply_bg_blur(el_node: El, blur: f32) -> El {
    if blur > 0.0 {
        el_node.blur(blur).scale(1.0 + (blur / 600.0).min(0.12))
    } else {
        el_node
    }
}

/// Raster images and native video surfaces ignore Rune's zero-layer colour matrix
/// (`El::brightness/contrast/saturate`), so background adjustments run the same CSS filter chain
/// through a small WGSL element shader that shades the isolated background layer on GPU.
const BG_ADJUST_SHADER_WGSL: &str = r#"
@fragment
fn fs_main(in: RuneShaderIn) -> @location(0) vec4<f32> {
    let c = rune_sample_srgb(in.uv);
    var rgb = c.rgb * rune_param(0);
    rgb = (rgb - vec3<f32>(0.5)) * rune_param(1) + vec3<f32>(0.5);
    rgb = clamp(rgb, vec3<f32>(0.0), vec3<f32>(1.0));
    let luma = dot(rgb, vec3<f32>(0.2126, 0.7152, 0.0722));
    rgb = clamp(mix(vec3<f32>(luma), rgb, rune_param(2)), vec3<f32>(0.0), vec3<f32>(1.0));
    return rune_from_srgb(vec4<f32>(rgb, c.a));
}
"#;

fn apply_bg_color_shader(el_node: El, bri: f32, con: f32, sat: f32) -> El {
    if (bri - 100.0).abs() < 0.01 && (con - 100.0).abs() < 0.01 && (sat - 100.0).abs() < 0.01 {
        return el_node;
    }
    static SPEC: std::sync::LazyLock<ShaderSpec> =
        std::sync::LazyLock::new(|| ShaderSpec::new(BG_ADJUST_SHADER_WGSL));
    let shader = ElementShader::new(&*SPEC)
        .uniform_f32(bri / 100.0)
        .uniform_f32(con / 100.0)
        .uniform_f32(sat / 100.0);
    el_node.shader(shader)
}

/// Renders the cross-fading wallpaper stack (`renderBgLayers` in `main-layout.tsx`).
/// Shared by the main fixed background and the top-fade mirror so both stay pixel-identical.
#[allow(clippy::too_many_arguments)]
fn bg_layers_layer(
    bg_layers: &[BgLayer],
    now_s: f64,
    bg_opacity: f32,
    bg_blur: f32,
    bg_bri: f32,
    bg_con: f32,
    bg_sat: f32,
    backdrop: Option<Color>,
) -> El {
    let mut container = col()
        .key("bg-layers-layer")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .inert();
    if let Some(bg) = backdrop {
        container = container.fill(bg);
    }
    let len = bg_layers.len();
    let bg_op_frac = bg_opacity / 100.0;
    for (i, layer) in bg_layers.iter().enumerate() {
        let age = (now_s - layer.added_at).max(0.0) as f32;
        let fade = if i + 1 == len {
            (age / 0.5).clamp(0.0, 1.0)
        } else {
            // Older layer underneath newest: fade out in sync with newest fade-in.
            let newest_age = (now_s - bg_layers[len - 1].added_at).max(0.0) as f32;
            1.0 - (newest_age / 0.5).clamp(0.0, 1.0)
        };
        if fade <= 0.001 {
            continue;
        }
        if let Some(px) = &layer.pixels {
            let (pw, ph) = px.size();
            if pw == 0 || ph == 0 {
                // 后台解码未完成前不绘制空句柄（也让下层旧壁纸在交叉淡化前保持完整显示）。
                continue;
            }
            let img = el()
                .w_full()
                .h_full()
                .pixels_fit(px, SurfaceFit::Fill)
                .opacity(bg_op_frac);
            let img = apply_bg_blur(img, bg_blur);
            let img = apply_bg_color_shader(img, bg_bri, bg_con, bg_sat);
            container = container.child(
                el()
                    .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .opacity(fade)
                    .inert()
                    .child(img),
            );
        }
    }
    container
}

thread_local! {
    static TITLEBAR_MEMO_EPOCH: std::cell::Cell<u64> = const { std::cell::Cell::new(0) };
}

fn hash_of<T: std::hash::Hash>(v: &T) -> u64 {
    use std::hash::Hasher;
    let mut h = std::collections::hash_map::DefaultHasher::new();
    v.hash(&mut h);
    h.finish()
}

/// A2 titlebar memo bypass: only while the search dropdown is open (text input + caret + results
/// sizing) run the original `title_bar::view_with` directly so typing never lags.
/// Bumps `TITLEBAR_MEMO_EPOCH` so the first post-bypass memo call rebuilds once from fresh state.
///
/// Neither the game-mode switch lens/drag nor the game-mode settings popover bypasses: bypassing
/// rebuilt the whole title bar (and its `backdrop_blur` pill/popover cards) on every commit for
/// the whole lens animation / while the popover stayed open, which made the card flicker and drop
/// its blur. Their discrete visual inputs are part of `titlebar_memo_version` instead, so the
/// memo stays warm (element identity + backdrop blur preserved) and the lens still animates
/// through its `Live` bindings.
fn titlebar_memo_bypass(_s: &AppState) -> bool {
    let search_open = with_ui(|u| u.search_open);
    if search_open {
        TITLEBAR_MEMO_EPOCH.with(|c| c.set(c.get().wrapping_add(1)));
    }
    search_open
}

/// A2 titlebar memo version for the non-bypassed tree (`search_open == false`).
/// Hashes only discrete/theme/language settings read by `view_with` and its children
/// (`bar_view` closed trigger, `game_mode_switch::view` pill + popover + switch lens/drag state, win controls).
/// Window width is excluded (layout repositions window controls on commit), except the viewport
/// size hashed for the popover scrim, which is built at viewport size.
fn titlebar_memo_version(
    s: &AppState,
    is_maximized: bool,
    window_focused: bool,
    caret_bits: Option<(u32, u32, u32, u32)>,
) -> u64 {
    let accent = (
        s.accent.r.to_bits(),
        s.accent.g.to_bits(),
        s.accent.b.to_bits(),
        s.accent.a.to_bits(),
    );
    let glass_blur = s.glass_blur.to_bits();
    let lang = crate::i18n::current_lang();
    let epoch = TITLEBAR_MEMO_EPOCH.with(std::cell::Cell::get);
    // Game-mode switch discrete visual inputs read by `theme_switch_sized` at build time:
    // which switch owns the lens, whether the lens/ring children are mounted (`lift > 0.0005`
    // threshold, the only per-frame value that changes the element tree) and the drag preview
    // fraction (track colour + thumb offset + instant offset motion). Continuous lift changes
    // ride `Live` bindings (`sw_lens_frac` / `sw_thumb_fill` / `sw_ring_color`), so they need no
    // rebuild and must stay out of the version.
    let gm_key = s
        .switch_lens_key
        .as_deref()
        .filter(|k| *k == "gm-manual-switch" || *k == "gm-auto-switch");
    let gm_switch = (
        gm_key,
        s.glass_on && s.switch_lens_visible && s.switch_lens_lift.get().clamp(0.0, 1.0) > 0.0005,
        s.drag_preview.get("gm-manual-switch").map(|f| f.to_bits()),
        s.drag_preview.get("gm-auto-switch").map(|f| f.to_bits()),
    );
    let ui_h = with_ui(|u| {
        hash_of(&(
            u.nav_position == "top",
            u.search_bar_visible,
            u.game_mode_visible,
            u.page_fs,
            u.gm_settings_open,
            u.query_live.as_str(),
            u.gm_preset.as_str(),
            u.gm_auto_on,
        ))
    });
    // The game-mode popover scrim is built at viewport size (`popover_backdrop`); rebuild on resize.
    let (vp_w, vp_h) = crate::ui::viewport_size();
    let viewport = (vp_w.to_bits(), vp_h.to_bits());
    hash_of(&(
        epoch,
        (is_maximized, window_focused, caret_bits),
        (s.dark, s.glass_on, glass_blur, accent),
        (lang.as_str(), s.font_key.as_str(), ui_h),
        gm_switch,
        viewport,
    ))
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let now_init = s.now;
    let need_init = with_ui(|u| !u.inited);
    if need_init {
        init_shell_once_from_view(s, now_init);
    }

    let (_win_w, win_h) = cx.window_size();
    let dark = s.dark;
    let base_bg = if dark { hex(0x0A0A0A) } else { hex(0xFAFAFA) }; // main-layout.tsx bgColor

    let (is_top, bg_mode, bg_layers, bg_blur, bg_opacity, bg_bri, bg_con, bg_sat, dynamic_video, now_s) =
        with_ui(|u| {
            (
                u.nav_position == "top",
                u.bg_mode.clone(),
                u.bg_layers.clone(),
                u.bg_blur,
                u.bg_opacity,
                u.bg_brightness,
                u.bg_contrast,
                u.bg_saturation,
                u.dynamic_bg_video.clone(),
                s.now,
            )
        });

    let show_dynamic = bg_mode == "dynamic" && !dynamic_video.is_empty();
    // During a video -> image/preset switch keep the last video frame underneath until the new
    // wallpaper layer has decoded pixels and finished fading in (avoids a black flash).
    let want_wallpaper = matches!(bg_mode.as_str(), "image" | "preset") && !bg_layers.is_empty();
    let wallpaper_faded = bg_layers
        .last()
        .is_some_and(|l| l.pixels.as_ref().is_some_and(|px| px.size().0 > 0 && px.size().1 > 0) && now_s - l.added_at >= 0.55);
    let has_live_video = with_ui(|u| u.video_player.is_some() && !u.dynamic_bg_video.is_empty());
    let linger_video = !show_dynamic && want_wallpaper && has_live_video && !wallpaper_faded;
    let show_video_layer = show_dynamic || linger_video;
    let show_any_bg = !bg_layers.is_empty() || show_dynamic;
    // React `main-layout.tsx`:
    //   const mirrorHasPicture = showAnyBg && bgLayers.length > 0;
    //   const topFadeEnabled = !showDynamicBg && (!liquidGlassEnabled || mirrorHasPicture);
    let mirror_has_picture = show_any_bg && !bg_layers.is_empty();
    let top_fade_enabled = !show_dynamic && (!s.glass_on || mirror_has_picture);

    let mut root = el()
        .w_full()
        .h_full()
        .fill(base_bg)
        .on_key_preview(|s: &mut AppState, ev: &KeyEvent, tx: &mut Tx| global_search::handle_key(s, ev, tx));

    // 1) Background layer stack (zIndex 0, fixed, non-interactive). Video renders first so a
    // wallpaper fading in over a lingering video frame stays visible above it.
    if show_any_bg {
        if show_video_layer {
            let video_info = with_ui(|u| {
                u.video_player.as_ref().map(|(p, pl)| {
                    let ready_since = u.video_ready_since;
                    (p.clone(), pl.clone(), ready_since)
                })
            });
            if let Some((_path, player, ready_since)) = video_info {
                let ready_alpha = if ready_since >= 0.0 {
                    (((now_s - ready_since) / 0.6).clamp(0.0, 1.0)) as f32
                } else {
                    0.0
                };
                let v = el()
                    .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                    .video(&player, SurfaceFit::Fill)
                    .opacity(ready_alpha * (bg_opacity / 100.0));
                let v = apply_bg_blur(v, bg_blur);
                let v = apply_bg_color_shader(v, bg_bri, bg_con, bg_sat);
                root = root.child(
                    el()
                        .key("bg-dynamic-video")
                        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                        .inert()
                        .child(v),
                );
            }
        }

        // Wallpaper cross-fade layers (`bgLayers` in React).
        if !bg_layers.is_empty() {
            root = root.child(bg_layers_layer(
                &bg_layers, now_s, bg_opacity, bg_blur, bg_bri, bg_con, bg_sat, None,
            ));
        }
    }

    // 2) Page content scroll container (`#app-main-scroll` zIndex 1):
    //    pt = 120 top-nav / 56 left-nav, pb = 32 (`pb=8`), pl = 32 top-nav / 128 left-nav, pr = 40.
    let pt_pad = if is_top { 120.0 } else { 56.0 };
    let pl_pad = if is_top { 32.0 } else { 128.0 };
    let inner_min_h = (win_h - pt_pad - 32.0).max(100.0);

    // Rune measures a viewport's scroll range from its direct child's own box height, so the
    // route root is the direct child (no fixed-height wrapper): auto-height pages scroll in
    // `#app-main-scroll`, while `.h_full()` page roots still resolve against the viewport box.
    // 页面切换不要过渡动画：入场整棵子树直接挂载（mount_whole），
    // 离场同样无动画。默认的 opacity 淡入淡出会让液态玻璃卡片的
    // backdrop blur 在动画期间失效（先透明、动画结束才恢复模糊）。
    let page_view = crate::pages::route_view(s, cx)
        .key(s.route.clone())
        .w_full()
        .min_h(inner_min_h)
        .mount_whole()
        .transition(rune::Transition::none());

    // 2) `#app-main-scroll` + top fade (React `main-layout.tsx` lines 378-453).
    //    Use zero-layer `clip_fade_linear` on the scroll viewport rather than `mask_linear` on an
    //    ancestor: an ancestor mask opens a full-window offscreen layer, forces a duplicate mirror
    //    wallpaper inside it, and cuts liquid-glass backdrop blur off the root wallpaper layer.
    let content_layer = col()
        .key("app-content-layer")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full();

    let mut scroll_view = col()
        .key("app-main-scroll")
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .min_h(0.0)
        .pt(pt_pad)
        .pb(32.0)
        .pl(pl_pad)
        .pr(40.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .on_scroll_offset_state(crate::shell::scrollbar::observe)
        .child(page_view);
    if top_fade_enabled {
        scroll_view = scroll_view.clip_fade_linear(0.0, 48.0, 0.0, 0.0);
    }

    let content_layer = content_layer.child(scroll_view);
    root = root.child(content_layer);
    if let Some(sb) = crate::shell::scrollbar::view(s) {
        root = root.child(sb);
    }

    // 3) Sidebar (zIndex 40) & 4) TitleBar (zIndex 999).
    let sidebar_el = if crate::glass::perf_a2() && !sidebar::memo_bypass(s) {
        let version = sidebar::memo_version(s);
        rune::memo("shell-sidebar", version, move || {
            crate::ui::squircleize(sidebar::view_inner(s))
        })
    } else {
        sidebar::view(s, cx)
    };
    root = root.child(sidebar_el);
    // Expanded player lives in one persistent shell slot in both card and page-fullscreen
    // modes; relocating it between the music page and the shell remounted the whole player
    // (cover textures, blurred layers, lyrics tree) and replayed its slide transition on
    // every fullscreen toggle.
    let expanded_host = if crate::pages::music::player_modes::expanded::is_page_fullscreen() {
        rune::el().key("music-expanded-host").pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
    } else {
        rune::el().key("music-expanded-host").pin(Some(pl_pad), Some(pt_pad), Some(40.0), Some(32.0))
    };
    let expanded_host = match crate::pages::music::player_modes::expanded::expanded_shell_view(s, cx) {
        Some(exp) => expanded_host.child(exp),
        None => expanded_host,
    };
    root = root.child(expanded_host);
    let titlebar_el = if crate::glass::perf_a2() && !titlebar_memo_bypass(s) {
        // Extract `Cx` values before `memo`: no `Cx` borrow enters or crosses the build closure.
        let is_maximized = cx.is_maximized();
        let window_focused = cx.window_focused();
        let caret_bits = cx.caret("global-search-input").map(|r| {
            (r[0].to_bits(), r[1].to_bits(), r[2].to_bits(), r[3].to_bits())
        });
        let version = titlebar_memo_version(s, is_maximized, window_focused, caret_bits);
        rune::memo("shell-titlebar", version, move || {
            crate::ui::squircleize(title_bar::view_with(s, is_maximized))
        })
    } else {
        title_bar::view_with(s, cx.is_maximized())
    };
    root = root.child(titlebar_el);
    root = root.child(
        rune::el()
            .key("app-modal-host")
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .overlay_target(crate::ui::APP_MODAL_ROOT),
    );

    // 5) Global overlays: startup ad (Home agent), our 3 global modals, DynamicIslandHost, toasts, close dialog.
    //    All of these use `.raise()`, which Rune orders among lifted passes by slot index; mounted after
    //    splash (slot 1) they would paint above splash. Mount them only once splash has finished.
    let overlays_unlocked = with_ui(|u| u.splash_hidden);
    let ad_overlay = if overlays_unlocked {
        crate::comp::ad::startup_ad_overlay(s)
    } else {
        None
    };
    let has_ad_overlay = ad_overlay.is_some();
    with_ui_mut(|u| {
        u.startup_ad_overlay_present = has_ad_overlay;
    });
    if let Some(e) = ad_overlay {
        root = root.child(e);
    }

    if overlays_unlocked {
        if let Some(e) = update_modal::view(s) {
            root = root.child(e);
        }
        if let Some(e) = prompt_modals::important_announcement_view(s) {
            root = root.child(e);
        }
        if let Some(e) = prompt_modals::star_prompt_view(s) {
            root = root.child(e);
        }

        if let Some(e) = crate::shell::dynamic_island::host_view(s, cx) {
            root = root.child(e);
        }

        if let Some(t) = crate::ui::toast_host(s) {
            root = root.child(t);
        }

        if let Some(cd) = close_dialog::overlay(s) {
            root = root.child(cd);
        }
    }

    // Host layers for page-local inline portals (full-window pinned, above sidebar/titlebar, below splash).
    for (key, target) in [
        ("steam-overlay-host", "steam-overlay-root"),
        ("nv-overlay-host", "nv-overlay-root"),
        ("sc-overlay-host", "sc-overlay-root"),
        ("pso-overlay-host", "pso-overlay-root"),
    ] {
        root = root.child(rune::el().key(key).pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).overlay_target(target));
    }

    root
}

pub(crate) fn init_shell_once_from_view(s: &AppState, now: f64) {
    let store_build = s.ctx.store_build();
    with_ui_mut(|u| {
        u.inited = true;
        reload_settings_from_store(u, now, store_build);
        u.carousel_next_at = now + u.carousel_interval.max(1.0) as f64;
        u.ann_scheduled_at = now + 1.5;
        u.last_settings_sync = now;
    });
    let cb = with_ui(|u| u.close_behavior.clone());
    nexbox_lib::tray::set_close_behavior(cb);
}

fn apply_external_appearance_settings(s: &mut AppState) -> bool {
    let mut changed = false;
    if let Some(accent_s) = crate::api::read_setting::<String>("theme-primary-color") {
        if let Ok(h) = u32::from_str_radix(accent_s.trim().trim_start_matches('#'), 16) {
            let c = hex(h);
            if (s.accent.r - c.r).abs() > 0.004 || (s.accent.g - c.g).abs() > 0.004 || (s.accent.b - c.b).abs() > 0.004 {
                s.accent = c;
                changed = true;
            }
        }
    }
    if let Some(g) = crate::api::read_setting::<bool>("liquid-glass-enabled") {
        if g != s.glass_on {
            s.glass_on = g;
            changed = true;
        }
    }
    if let Some(b) = setting_f32_opt("liquid-glass-blur") {
        if (s.glass_blur - b).abs() > 0.01 {
            s.glass_blur = b.clamp(1.0, 10.0);
            changed = true;
        }
    }
    changed
}

fn setting_f32_opt(key: &str) -> Option<f32> {
    crate::api::read_setting::<f64>(key).map(|v| v as f32)
}

struct LensBgRgbaResult {
    sig: (u64, u64),
    rgba: Option<(u32, u32, std::sync::Arc<[u8]>)>,
}

static LENS_BG_RGBA_READY: std::sync::Mutex<Option<LensBgRgbaResult>> = std::sync::Mutex::new(None);
static LENS_BG_RGBA_INFLIGHT: std::sync::Mutex<Option<(u64, u64)>> = std::sync::Mutex::new(None);

/// 透镜背景（≤max_w×max_h）的目标尺寸：`sync_lens_bg` 与 `downscale_rgba_box` 必须共用同一公式，
/// 否则复用判断 `existing.width == 源图宽` 会永远失配，每 poll 重新派生转换线程把 CPU/内存打爆。
fn lens_bg_target_dims(w: u32, h: u32, max_w: u32, max_h: u32) -> (u32, u32) {
    if w <= max_w && h <= max_h {
        return (w, h);
    }
    let s = (w as f32 / max_w as f32)
        .max(h as f32 / max_h as f32)
        .max(1.0);
    let nw = ((w as f32 / s).round() as u32).clamp(1, w);
    let nh = ((h as f32 / s).round() as u32).clamp(1, h);
    (nw, nh)
}

/// 将 RGBA 背景降采样到不超过 `max_w × max_h`（最近邻采样：透镜底图本身要重度模糊，
/// 视觉无差；O0 开发构建下比区域平均少 ~8 倍循环，启动 CPU 明显更低）。
fn downscale_rgba_box(w: u32, h: u32, data: Vec<u8>, max_w: u32, max_h: u32) -> (u32, u32, Vec<u8>) {
    let (nw, nh) = lens_bg_target_dims(w, h, max_w, max_h);
    if nw == w && nh == h {
        return (w, h, data);
    }
    let wu = w as usize;
    let nw_u = nw as usize;
    let nh_u = nh as usize;
    let mut out = vec![0u8; nw_u * nh_u * 4];
    let mut x_map = vec![0usize; nw_u];
    for (x, slot) in x_map.iter_mut().enumerate() {
        *slot = ((x * wu) / nw_u).min(wu - 1);
    }
    for y in 0..nh_u {
        let sy = ((y * h as usize) / nh_u).min(h as usize - 1);
        let src_row = sy * wu * 4;
        let dst_row = y * nw_u * 4;
        for x in 0..nw_u {
            let si = src_row + x_map[x] * 4;
            let di = dst_row + x * 4;
            out[di] = data[si];
            out[di + 1] = data[si + 1];
            out[di + 2] = data[si + 2];
            out[di + 3] = data[si + 3];
        }
    }
    (nw, nh, out)
}

fn spawn_lens_bg_rgba(px: rune::Pixels, sig: (u64, u64)) -> bool {
    std::thread::Builder::new()
        .name("nexbox-lens-bg".into())
        .spawn(move || {
            let converted = px.to_rgba();
            let still_current = LENS_BG_RGBA_INFLIGHT
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
                == Some(&sig);
            if still_current {
                let Some((w, h, data)) = converted else {
                    // 像素尚未就绪：保留 inflight 标记，等壁纸解码完成后的下一次状态变化再重建，
                    // 不在这里反复清标记重试（避免空转派生线程）。
                    return;
                };
                // 顺手用同一份 RGBA 采样出背景亮度（避免 `background_luma` 为同一张壁纸再转一份全图 RGBA）。
                if let Some(luma) = crate::shell::ui_state::compute_luma_from_rgba(w, h, &data) {
                    crate::shell::ui_state::store_background_luma(sig, luma);
                }
                // 透镜背景只作模糊折射底图：限制到 1280×720 以内（3.5MB 替代 4K 的 31.64MB CPU 副本与上传纹理）。
                let (dw, dh, ddata) = downscale_rgba_box(w, h, data, 1280, 720);
                let rgba = Some((dw, dh, std::sync::Arc::from(ddata)));
                LENS_BG_RGBA_INFLIGHT.lock().unwrap_or_else(|e| e.into_inner()).take();
                let mut ready = LENS_BG_RGBA_READY.lock().unwrap_or_else(|e| e.into_inner());
                *ready = Some(LensBgRgbaResult { sig, rgba });
                crate::api::wake_ui();
            }
        })
        .is_ok()
}

/// Keep the sidebar lens raw background snapshot in sync with the active wallpaper layer and
/// background appearance settings (original lens samples `<img data-nexbox-background-source>`).
/// Pixel conversion runs on a worker thread so wallpaper decode/convert never blocks poll.
fn sync_lens_bg(s: &mut AppState) -> bool {
    let meta = with_ui(|u| {
        if u.bg_mode != "image" && u.bg_mode != "preset" {
            return None;
        }
        let px = u.bg_layers.last()?.pixels.clone()?;
        Some((
            px,
            (u.bg_opacity / 100.0).clamp(0.0, 1.0),
            u.bg_brightness / 100.0,
            u.bg_contrast / 100.0,
            u.bg_saturation / 100.0,
            u.bg_blur,
        ))
    });
    let Some((px, opacity, brightness, contrast, saturation, bg_blur)) = meta else {
        return s.lens_bg.take().is_some();
    };
    let blur = s.glass_blur.max(bg_blur);
    let sig = px.signature();
    let (w, h) = px.size();
    if w == 0 || h == 0 {
        // 壁纸刚重新解码/尚未就绪：等 background_tick 拿到真实像素后再派生转换线程，
        // 避免对空句柄反复派生 worker（to_rgba 返回 None）。
        return false;
    }
    let (ew, eh) = lens_bg_target_dims(w, h, 1280, 720);
    if let Some(existing) = s.lens_bg.as_mut() {
        if existing.signature == sig && existing.width == ew && existing.height == eh {
            let mut changed = false;
            let mut set = |dst: &mut f32, val: f32| {
                if (*dst - val).abs() > 0.0005 {
                    *dst = val;
                    changed = true;
                }
            };
            set(&mut existing.opacity, opacity);
            set(&mut existing.brightness, brightness);
            set(&mut existing.contrast, contrast);
            set(&mut existing.saturation, saturation);
            set(&mut existing.blur, blur);
            return changed;
        }
    }
    let ready = {
        let mut guard = LENS_BG_RGBA_READY.lock().unwrap_or_else(|e| e.into_inner());
        if guard.as_ref().is_some_and(|r| r.sig == sig) {
            guard.take()
        } else {
            None
        }
    };
    if let Some(LensBgRgbaResult { rgba, .. }) = ready {
        let Some((tw, th, data)) = rgba else {
            return s.lens_bg.take().is_some();
        };
        if tw == 0 || th == 0 || data.len() < tw as usize * th as usize * 4 {
            return s.lens_bg.take().is_some();
        }
        s.lens_bg = Some(crate::glass::LensBgTex {
            signature: sig,
            width: tw,
            height: th,
            rgba: data,
            opacity,
            brightness,
            contrast,
            saturation,
            blur,
        });
        return true;
    }
    let need_spawn = {
        let mut inflight = LENS_BG_RGBA_INFLIGHT.lock().unwrap_or_else(|e| e.into_inner());
        if *inflight == Some(sig) {
            false
        } else {
            *inflight = Some(sig);
            true
        }
    };
    if need_spawn && !spawn_lens_bg_rgba(px.clone(), sig) {
        LENS_BG_RGBA_INFLIGHT.lock().unwrap_or_else(|e| e.into_inner()).take();
        let Some((tw, th, data)) = px.to_rgba() else {
            return s.lens_bg.take().is_some();
        };
        if tw == 0 || th == 0 || data.len() < tw as usize * th as usize * 4 {
            return s.lens_bg.take().is_some();
        }
        s.lens_bg = Some(crate::glass::LensBgTex {
            signature: sig,
            width: tw,
            height: th,
            rgba: data.into(),
            opacity,
            brightness,
            contrast,
            saturation,
            blur,
        });
        return true;
    }
    false
}

fn background_tick(_s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    let mut wake_ms: Option<u64> = None;
    // 逐帧动画（交叉淡化 / 视频就绪淡入）要的是"下一帧"：`wake_after(ZERO)` 跟显示器刷新率走。
    let mut next_frame = false;

    // Carousel (`background-context.tsx` lines 582-610: non-persisted index rotation).
    with_ui_mut(|u| {
        if u.carousel_interval < 1.0 {
            u.carousel_interval = 1.0;
        }
        if u.carousel_next_at <= 0.0 {
            u.carousel_next_at = now + u.carousel_interval;
        }
        let is_preset_car = u.bg_mode == "preset" && u.carousel_enabled;
        let is_image_car = u.bg_mode == "image" && u.carousel_enabled && u.custom_bg_images.len() > 1;
        if is_preset_car || is_image_car {
            if now >= u.carousel_next_at {
                u.carousel_next_at = now + u.carousel_interval.max(1.0);
                if is_preset_car {
                    u.preset_idx_runtime = (u.preset_idx_runtime + 1) % PRESET_PATHS.len();
                } else {
                    let n = u.custom_bg_images.len().max(1);
                    u.bg_idx_runtime = (u.bg_idx_runtime + 1) % n;
                }
                changed = true;
            }
        } else {
            u.carousel_next_at = now + u.carousel_interval.max(1.0);
        }
    });

    // Cross-fade layer stack (`main-layout.tsx` `bgLayers`). 自动轮播与手动切换共用同一套 0.5s
    // 交叉淡化（新图层以 added_at = now 入栈，旧图层在下方向下淡出），不再瞬间硬切。
    with_ui_mut(|u| {
        let desired = desired_wallpaper_src(u);
        let last_src = u.bg_layers.last().map(|l| l.src.as_ref());
        if desired.as_deref() != last_src {
            match desired {
                Some(src) => {
                    let pixels = wallpaper_pixels(&src);
                    u.bg_layers.push(BgLayer { src, pixels, added_at: now });
                    u.bg_ready_sig = None;
                    u.bg_fade_pending = true;
                    if u.bg_layers.len() > 4 {
                        let drop_n = u.bg_layers.len() - 4;
                        u.bg_layers.drain(..drop_n);
                    }
                }
                None => {
                    u.bg_layers.clear();
                    u.bg_ready_sig = None;
                }
            }
            changed = true;
        }
        let mut reattached = false;
        for layer in &mut u.bg_layers {
            if layer.pixels.is_none() {
                // 隐藏/最小化期间不重新解码壁纸（on_main_visibility 已主动丢弃像素释放内存），恢复可见后再加载。
                if crate::app::is_main_shown() {
                    // 句柄尚未拿到时返回 true 会画出零变化的重复帧；只在真正拿到句柄时才标脏。
                    if let Some(px) = wallpaper_pixels(&layer.src) {
                        layer.pixels = Some(px);
                        layer.added_at = now;
                        reattached = true;
                        changed = true;
                        // 恢复后可能仍在后台解码：补一次 32ms 轮询，别只靠 500ms 的常规唤醒。
                        wake_ms = Some(wake_ms.map_or(32, |m| m.min(32)));
                    }
                } else {
                    wake_ms = Some(wake_ms.map_or(500, |m| m.min(500)));
                }
            } else if layer.pixels.as_ref().is_some_and(|px| px.size().0 == 0 || px.size().1 == 0) {
                // ImageCache 句柄已返回但像素仍在后台解码：淡入起点对齐到解码完成时刻，
                // 并低频轮询即可（像素就绪时 Rune 的图像 waker 也会主动触发重绘）。
                layer.added_at = now;
                wake_ms = Some(wake_ms.map_or(32, |m| m.min(32)));
            }
        }
        if reattached {
            u.bg_ready_sig = None;
            u.bg_fade_pending = false;
        }
        if u.bg_layers.iter().any(|l| l.pixels.is_none()) {
            wake_ms = Some(wake_ms.map_or(50, |m| m.min(50)));
        }
    });

    // 解码未完成时 added_at 每轮都在对齐 now，绝不能据此判定 fade_running（否则解码全程会按 ZERO 间隔满速空画空图层）。
    let (top_decoded, fade_running) = with_ui(|u| {
        let last = u.bg_layers.last();
        let decoded = last
            .and_then(|l| l.pixels.as_ref())
            .is_some_and(|px| {
                let (w, h) = px.size();
                w > 0 && h > 0
            });
        let fading = last.is_some_and(|l| decoded && now - l.added_at < 0.55);
        (decoded, fading)
    });

    // 恢复可见/切壁纸后重新解码完成时强制标脏并重播淡入：只靠 `added_at` 的 0.55s 窗口会在解码
    // 耗时超过窗口时错过重绘，窗口恢复后背景停在黑色直到其它事件偶然触发重建。
    let decoded_sig = with_ui(|u| {
        u.bg_layers.last().and_then(|l| l.pixels.as_ref()).and_then(|px| {
            let (w, h) = px.size();
            (w > 0 && h > 0).then(|| px.signature())
        })
    });
    let (newly_ready, fade_started) = with_ui_mut(|u| {
        if u.bg_ready_sig == decoded_sig {
            return (false, false);
        }
        u.bg_ready_sig = decoded_sig;
        if decoded_sig.is_some() {
            // 只有新切壁纸/重新挂载后的首次解码才重播淡入；恢复可见时若签名变化只重绘、不重启淡入，避免闪黑。
            let fade = std::mem::take(&mut u.bg_fade_pending);
            if fade {
                if let Some(l) = u.bg_layers.last_mut() {
                    l.added_at = now;
                }
            }
            (true, fade)
        } else {
            (false, false)
        }
    });
    if newly_ready {
        if fade_started {
            next_frame = true;
        }
        changed = true;
    }

    // Prune old cross-fade layers cleanly (等新图层像素解码完成后再推进交叉淡化，避免向空图层淡出)。
    with_ui_mut(|u| {
        if u.bg_layers.len() > 1 && top_decoded {
            let last_added = u.bg_layers.last().map(|l| l.added_at).unwrap_or(now);
            if now - last_added > 0.55 {
                if let Some(last) = u.bg_layers.last().cloned() {
                    u.bg_layers.clear();
                    u.bg_layers.push(last);
                    changed = true;
                }
            } else {
                next_frame = true;
                changed = true;
            }
        }
    });
    // Drive the newest layer's fade-in (including single-layer fade after switching from video)
    // so it animates over the lingering video instead of flashing black.
    if fade_running {
        next_frame = true;
        changed = true;
    }

    // Dynamic video player lifecycle (`main-layout.tsx` video element + visibility pause).
    let bg_mode_vid = with_ui(|u| u.dynamic_bg_video.clone());
    let mode_now = with_ui(|u| u.bg_mode.clone());
    if mode_now == "dynamic" && !bg_mode_vid.is_empty() {
        let need_create = with_ui(|u| match &u.video_player {
            Some((p, _)) => p != &bg_mode_vid,
            None => true,
        });
        if need_create {
            let player = rune::Player::file(bg_mode_vid.clone());
            player.set_looping(true);
            player.set_muted(true);
            player.play();
            with_ui_mut(|u| {
                u.video_player = Some((bg_mode_vid.clone(), player));
                u.video_ready_since = -1.0;
                u.video_paused_by_hide = false;
            });
            changed = true;
        }

        let ready_state = with_ui(|u| {
            u.video_player.as_ref().map(|(_, pl)| (pl.is_playing() || pl.time() > 0.0, u.video_ready_since))
        });
        if let Some((is_ready, since)) = ready_state {
            if is_ready && since < 0.0 {
                with_ui_mut(|u| {
                    u.video_ready_since = now;
                });
                changed = true;
            } else if since >= 0.0 && now - since < 0.6 {
                next_frame = true;
                changed = true;
            }
        }
    } else {
        let linger_keep = matches!(mode_now.as_str(), "image" | "preset")
            && with_ui(|u| {
                u.video_player.is_some()
                    && desired_wallpaper_src(u).is_some()
                    && !u.bg_layers
                        .last()
                        .is_some_and(|l| l.pixels.is_some() && now - l.added_at >= 0.55)
            });
        if linger_keep {
            // Keep the last video frame visible while the wallpaper fades in on top.
            next_frame = true;
        } else {
            let had_player = with_ui_mut(|u| {
                let had = u.video_player.is_some();
                u.video_player = None;
                u.video_ready_since = -1.0;
                had
            });
            if had_player {
                changed = true;
            }
        }
    }

    if let Some(ms) = wake_ms {
        tx.wake_after(Duration::from_millis(ms));
    }
    if next_frame {
        // 0.5s 交叉淡化 / 0.6s 视频淡入按 ~60fps 推进即可；ZERO 在 180Hz 屏上会触发 unpaced 满速连画（3 倍 CPU）。
        tx.wake_after(Duration::from_millis(16));
    }

    changed
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    // Frame-trace attribution: remember which shell poller asked for this redraw (`NEXBOX_FRAME_TRACE`).
    use crate::frame_trace::{note_source, src};
    let listeners_ok = with_ui(|u| u.listeners_registered);
    if !listeners_ok {
        init_shell_once(s, now);
    }

    let (dt, route_changed, need_settings_sync, last_settings_sync_val) = with_ui_mut(|u| {
        let dt = if u.last_poll_at <= 0.0 {
            0.016_f32
        } else {
            (now - u.last_poll_at).clamp(0.001, 0.1) as f32
        };
        u.last_poll_at = now;
        u.now = now;

        let route_changed = u.last_route_for_scroll != s.route;
        if route_changed {
            u.last_route_for_scroll = s.route.clone();
        }

        let need_settings_sync = now - u.last_settings_sync >= 0.5;
        let val = u.last_settings_sync;
        (dt, route_changed, need_settings_sync, val)
    });

    let mut changed = false;
    if DEFERRED_HOTKEY_SYNC.load(std::sync::atomic::Ordering::Relaxed) && !crate::comp::recorders::any_recording() {
        DEFERRED_HOTKEY_SYNC.store(false, std::sync::atomic::Ordering::Relaxed);
        s.pages.settings.hotkeys.inited = false;
        changed = true;
    }
    if route_changed {
        tx.scroll_to_instant("app-main-scroll", 0.0, 0.0);
    }

    if need_settings_sync || last_settings_sync_val < 0.0 {
        let store_build = s.ctx.store_build();
        let (settings_changed, layout_changed) = with_ui_mut(|u| reload_settings_from_store(u, now, store_build));
        if settings_changed {
            changed = true;
            note_source(src::SHELL_OTHER);
        }
        if layout_changed {
            sidebar::retarget_for_layout(s);
            changed = true;
            note_source(src::SHELL_OTHER);
        }
        if apply_external_appearance_settings(s) {
            changed = true;
            note_source(src::SHELL_OTHER);
        }
    }

    // Startup `main_window_ready` handshake (App.tsx line 173).
    let send_ready = with_ui_mut(|u| {
        if !u.main_window_ready_sent {
            u.main_window_ready_sent = true;
            true
        } else {
            false
        }
    });
    if send_ready {
        crate::api::call_bg("main_window_ready", json!({}));
    }

    // Startup default page redirect (`StartupPageRedirect` in App.tsx, runs once on "/" only).
    let do_redirect = with_ui_mut(|u| {
        if !u.startup_redirect_done {
            u.startup_redirect_done = true;
            true
        } else {
            false
        }
    });
    if do_redirect {
        if s.route == "/" {
            if let Some(target) = crate::api::read_setting::<String>("nexbox_startup_page") {
                let t_trim = target.trim();
                if t_trim != "/" && STARTUP_PAGE_VALUES.contains(&t_trim) {
                    s.navigate_replace(t_trim);
                    changed = true;
                }
            }
        }
    }

    if !with_ui(|u| u.splash_hidden) {
        let mut splash_poll_changed = changed;
        if background_tick(s, now, tx) {
            splash_poll_changed = true;
            note_source(src::SHELL_BG);
        }
        if sync_lens_bg(s) {
            splash_poll_changed = true;
            note_source(src::SHELL_OTHER);
        }
        let (splash_changed, splash_just_done) = splash::poll(s, now, tx);
        if splash_changed {
            splash_poll_changed = true;
            note_source(src::SHELL_OTHER);
        }
        if with_ui(|u| u.splash_main_mounted) {
            // Pre-mount under opaque splash: run sidebar lens/capture poll so `lens_content`
            // is captured before fade-out (otherwise home icon under lens is blank until splash ends).
            if sidebar::poll(s, now, dt, tx) {
                splash_poll_changed = true;
                note_source(src::SHELL_SIDEBAR);
            }
            if crate::ui::theme_switch::poll(s, now, dt, tx) {
                splash_poll_changed = true;
                note_source(src::SHELL_SWITCH);
            }
            if crate::ui::slider::poll(s, tx) {
                splash_poll_changed = true;
                note_source(src::SHELL_OTHER);
            }
            if game_mode_switch::poll(s, now, tx) {
                splash_poll_changed = true;
                note_source(src::SHELL_OTHER);
            }
        }
        if splash_just_done {
            splash::start_post_splash_tasks(&s.ctx);
            splash_poll_changed = true;
        }
        return splash_poll_changed;
    }

    if background_tick(s, now, tx) {
        changed = true;
        note_source(src::SHELL_BG);
    }
    if sync_lens_bg(s) {
        changed = true;
        note_source(src::SHELL_OTHER);
    }

    // Splash progress + fade (`SplashScreen.tsx`).
    let (splash_changed, splash_just_done) = splash::poll(s, now, tx);
    if splash_just_done {
        splash::start_post_splash_tasks(&s.ctx);
    }
    if splash_changed {
        changed = true;
        note_source(src::SHELL_OTHER);
    }
    let startup_complete = !splash::is_showing();

    if sidebar::poll(s, now, dt, tx) {
        changed = true;
        note_source(src::SHELL_SIDEBAR);
    }
    if crate::ui::theme_switch::poll(s, now, dt, tx) {
        changed = true;
        note_source(src::SHELL_SWITCH);
    }
    if crate::ui::slider::poll(s, tx) {
        changed = true;
        note_source(src::SHELL_OTHER);
    }
    if game_mode_switch::poll(s, now, tx) {
        changed = true;
        note_source(src::SHELL_OTHER);
    }
    if global_search::poll(s, now, tx) {
        changed = true;
        note_source(src::SHELL_OTHER);
    }
    if update_modal::poll(s, now, tx, startup_complete) {
        changed = true;
        note_source(src::SHELL_OTHER);
    }
    if prompt_modals::poll(s, now, startup_complete) {
        changed = true;
        note_source(src::SHELL_OTHER);
    }

    // Ensure periodic timers always get a `poll` callback even when window is unfocused.
    tx.wake_after(Duration::from_millis(500));

    changed
}

pub fn key_handler(s: &mut AppState, ev: &KeyEvent, tx: &mut Tx) -> bool {
    // GlobalSearch Ctrl+K and its open-dropdown navigation/Escape/Enter keys.
    if global_search::handle_key(s, ev, tx) {
        return true;
    }

    if !matches!(ev.key, rune::Key::Escape) {
        return false;
    }
    if ev.mods.ctrl || ev.mods.alt || ev.mods.cmd || ev.mods.shift || ev.mods.logo {
        return false;
    }
    if tx.key_repeat() {
        return false;
    }

    // CloseConfirmDialog Esc -> close dialog.
    if s.close_confirm_open {
        s.close_confirm_open = false;
        s.pending_close_label = None;
        with_ui_mut(|u| {
            u.close_dont_ask = false;
        });
        return true;
    }

    // Game mode popover Esc -> close popover.
    if game_mode_switch::settings_open() {
        game_mode_switch::close_settings();
        return true;
    }

    // ImportantAnnouncementModal forbids Esc close (`closeOnEsc={false}`); swallow so Esc-back does not fire.
    if s.global_modal.as_deref() == Some("important-announcement") {
        return true;
    }

    // Other global modals handle Esc via their own `modal_tx` dismiss callbacks (also blocks Esc-back).
    if s.global_modal.is_some() {
        return false;
    }

    // CustomSelect dropdowns close on Esc.
    if s.open_select.is_some() {
        s.open_select = None;
        return true;
    }

    // Focused text inputs keep Esc for themselves (`use-esc-back.ts`).
    if tx.text_focused() {
        return false;
    }

    // `use-esc-back.ts`: navigate to parent entry page, no-op on top-level routes.
    let route_clean = s.route.split('?').next().unwrap_or(&s.route).to_string();
    if let Some(parent) = crate::widgets::resolve_parent(&route_clean) {
        s.navigate(parent);
        tx.scroll_to_instant("app-main-scroll", 0.0, 0.0);
        true
    } else {
        false
    }
}
