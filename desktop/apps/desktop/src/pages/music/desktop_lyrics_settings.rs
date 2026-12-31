//! DesktopLyricsSettingsModal.tsx. OWNER: Music M3. Keep `overlay` signature unchanged.

use std::cell::{Cell, RefCell};
use std::collections::HashSet;
use std::rc::Rc;

use base64::Engine;
use rune::{
    col, el, icon, row, text, Color, El, FileDialogOptions, ScrollSpec, Shadow, Tx,
};
use serde_json::json;

use crate::pages::music::lyrics_views::karaoke::css_color_to_hex;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_3XL};
use crate::ui::{self, SelectOption, ThemeSwitchSize};

const SYSTEM_FONTS_TAG: &str = "dl-settings-system-fonts";
const FONT_SIZE_SLIDER_KEY: &str = "dl-font-size-slider";

thread_local! {
    static SYSTEM_FONTS: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
    static SYSTEM_FONTS_REQUESTED: Cell<bool> = const { Cell::new(false) };
    static HOTKEY_CACHE: RefCell<String> = RefCell::new(String::new());
    static HOTKEY_LOADED: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn persist_dl(key: &str, val: serde_json::Value) {
    let ctx = crate::api::ctx();
    if let Ok(store) = ctx.store("music-player-settings.json") {
        store.set(key.to_string(), val);
        let _ = store.save();
    }
}

fn load_saved_hotkey() -> String {
    HOTKEY_LOADED.with(|loaded| {
        if !loaded.get() {
            loaded.set(true);
            let v = crate::api::read_setting::<String>("lyrics-btn-hotkey").unwrap_or_default();
            HOTKEY_CACHE.with(|c| *c.borrow_mut() = v);
        }
    });
    HOTKEY_CACHE.with(|c| c.borrow().clone())
}

pub(crate) fn sync_external_hotkey(val: &str) {
    HOTKEY_CACHE.with(|c| *c.borrow_mut() = val.to_string());
    HOTKEY_LOADED.with(|loaded| loaded.set(true));
    crate::api::write_setting("lyrics-btn-hotkey", &val.to_string());
}

fn save_lyrics_hotkey(s: &mut AppState, val: &str) {
    HOTKEY_CACHE.with(|c| *c.borrow_mut() = val.to_string());
    crate::api::call_bg("set_lyrics_btn_hotkey", json!({ "shortcut": val }));
    crate::api::write_setting("lyrics-btn-hotkey", &val.to_string());
    s.open_select = None;
}

fn get_font_label(file_name: &str) -> String {
    let base = strip_font_ext(file_name);
    let suffixes = [
        "-Medium", "_Medium", "-Regular", "_Regular", "-Bold", "_Bold", "-Light", "_Light",
        "-Thin", "_Thin", "-Black", "_Black", "-SemiBold", "_SemiBold", "-ExtraBold", "_ExtraBold",
    ];
    let mut s = base.as_str();
    let lower = s.to_ascii_lowercase();
    for suf in suffixes {
        if lower.ends_with(&suf.to_ascii_lowercase()) {
            s = &s[..s.len() - suf.len()];
            break;
        }
    }
    // Strip trailing version digits (`-1`, `_2` etc.) like font-context regex `[-_](\d+|...)$`.
    let b = s.as_bytes();
    let mut i = b.len();
    while i > 0 && b[i - 1].is_ascii_digit() {
        i -= 1;
    }
    if i < b.len() && i > 0 && (b[i - 1] == b'-' || b[i - 1] == b'_') {
        s = &s[..i - 1];
    }
    s.replace(['-', '_'], " ")
}

fn strip_font_ext(name: &str) -> String {
    for ext in [".ttf", ".otf", ".woff2", ".woff"] {
        if name.len() > ext.len() && name[name.len() - ext.len()..].eq_ignore_ascii_case(ext) {
            return name[..name.len() - ext.len()].to_string();
        }
    }
    name.to_string()
}

fn font_format_of(name: &str) -> &'static str {
    match name.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str() {
        "otf" => "opentype",
        "woff2" => "woff2",
        "woff" => "woff",
        _ => "truetype",
    }
}

fn import_font_from_path(s: &mut AppState, path: std::path::PathBuf) {
    let bytes = match std::fs::read(&path) {
        Ok(b) => b,
        Err(e) => {
            s.toast("error", format!("字体导入失败: {e}"));
            return;
        }
    };
    if bytes.is_empty() {
        s.toast("error", "字体导入失败");
        return;
    }
    let file_name = path.file_name().and_then(|n| n.to_str()).unwrap_or("CustomFont").to_string();
    // React: value = file.name.replace(/\.(ttf|otf|woff|woff2)$/i, "").replace(/\s+/g, "-")
    let raw_base = strip_font_ext(&file_name);
    let mut value = String::with_capacity(raw_base.len());
    let mut in_ws = false;
    for ch in raw_base.chars() {
        if ch.is_whitespace() {
            if !in_ws {
                value.push('-');
                in_ws = true;
            }
        } else {
            value.push(ch);
            in_ws = false;
        }
    }

    let ctx = s.ctx.clone();
    let mut records: Vec<serde_json::Value> = Vec::new();
    if let Ok(store) = ctx.store("settings.json") {
        if let Some(arr) = store.get("app-custom-fonts").and_then(|v| v.as_array().cloned()) {
            records = arr;
        }
    }
    if records.iter().any(|r| r.get("value").and_then(|v| v.as_str()) == Some(value.as_str())) {
        s.toast("warning", "已存在同名自定义字体");
        return;
    }

    let label = get_font_label(&file_name);
    let data = base64::engine::general_purpose::STANDARD.encode(&bytes);
    let format = font_format_of(&file_name);
    rune::text::add_font(bytes);

    records.push(json!({
        "value": value,
        "label": label,
        "data": data,
        "format": format,
    }));
    crate::api::write_setting("app-custom-fonts", &records);

    s.pages.music.music.set_desktop_lyrics_font_family(&ctx, &value);
    persist_dl("desktopLyricsFontFamily", json!(value));
    s.pages.music.music.emit_desktop_lyrics_data(&ctx);
    s.toast("success", "字体导入成功");
}

fn build_font_options(s: &AppState) -> Vec<SelectOption> {
    // Kick off system font enumeration once (cached result used immediately).
    if !SYSTEM_FONTS_REQUESTED.with(|c| c.get()) {
        SYSTEM_FONTS_REQUESTED.with(|c| c.set(true));
        crate::api::spawn_call(SYSTEM_FONTS_TAG, "get_system_fonts", json!({}));
    }
    if let Some(Ok(v)) = s.peek_query(SYSTEM_FONTS_TAG) {
        if let Some(arr) = v.as_array() {
            let mut names: Vec<String> = Vec::new();
            for item in arr {
                let zh = item.get("supports_chinese").and_then(|b| b.as_bool()).unwrap_or(false);
                if !zh {
                    continue;
                }
                if let Some(name) = item.get("name").and_then(|n| n.as_str()) {
                    let t = name.trim();
                    if !t.is_empty() {
                        names.push(t.to_string());
                    }
                }
            }
            SYSTEM_FONTS.with(|c| *c.borrow_mut() = names);
        }
    }
    let sys_fonts = SYSTEM_FONTS.with(|c| c.borrow().clone());

    let mut seen: HashSet<String> = HashSet::new();
    seen.insert(String::new());
    let mut opts = vec![SelectOption::new("", "跟随全局字体（默认）")];

    let builtins = [
        ("MiSans", "MiSans"),
        ("Sinter-Regular", "Sinter"),
        ("AiDianFengYaHei", "AiDianFengYaHei"),
        ("Cubic", "Cubic"),
        ("NotoSerifSC-900", "思源宋体 900"),
    ];
    for (val, label) in builtins {
        if seen.insert(val.to_string()) {
            opts.push(SelectOption::new(val, label).badge("全局"));
        }
    }

    if let Ok(store) = s.ctx.store("settings.json") {
        if let Some(arr) = store.get("app-custom-fonts").and_then(|v| v.as_array().cloned()) {
            for item in arr {
                let val = item.get("value").and_then(|v| v.as_str()).unwrap_or("").trim().to_string();
                if val.is_empty() || seen.contains(&val) {
                    continue;
                }
                let label = item
                    .get("label")
                    .and_then(|l| l.as_str())
                    .map(|l| l.to_string())
                    .unwrap_or_else(|| val.clone());
                seen.insert(val.clone());
                opts.push(SelectOption::new(val, label).badge("自定义"));
            }
        }
    }

    for v in sys_fonts {
        let t = v.trim().to_string();
        if t.is_empty() || !seen.insert(t.clone()) {
            continue;
        }
        opts.push(SelectOption::new(t.clone(), t).badge("系统"));
    }
    opts
}

fn label_block(title: &str, desc: Option<&str>, label_color: Color, sub_color: Color) -> El {
    let mut c = col().w_full().items_start();
    c = c.child(text(title.to_string()).font(ts(14.0, 500.0)).color(label_color).mb(if desc.is_some() { 4.0 } else { 8.0 }));
    if let Some(d) = desc {
        c = c.child(text(d.to_string()).font(ts(12.0, 400.0)).color(sub_color).mb(8.0));
    }
    c
}

fn outline_accent_btn(label: &str, icon_el: Option<El>, full_w: bool, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let pal = s.pal();
    let accent = pal.accent;
    let mut bg = Color::TRANSPARENT;
    let mut hover_bg = accent.alpha(0.12);
    if !s.glass_on {
        bg = pal.solid_accent_tint(0.14);
        hover_bg = pal.solid_accent_tint(0.22);
    }
    let mut r = row()
        .h(32.0)
        .px(12.0)
        .radius(8.0).continuous_corners()
        .border(1.0, accent)
        .fill(bg)
        .hover(hover_bg)
        .items_center()
        .justify_center()
        .gap(6.0)
        .on_press(on_press);
    if full_w {
        r = r.w_full();
    }
    r = r.shrink_by(0.0);
    if let Some(ic) = icon_el {
        r = r.child(ic);
    }
    r.child(text(label.to_string()).font(ts(14.0, 500.0)).color(accent))
}

fn line_count_btn(label: &str, selected: bool, left_side: bool, s: &AppState, count: i32) -> El {
    let pal = s.pal();
    let accent = pal.accent;
    let sub_color = if s.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let modal_border = if s.dark { hex(0x333333) } else { hex(0xE2E8F0) };
    let corners = if left_side {
        [12.0, 0.0, 12.0, 0.0]
    } else {
        [0.0, 12.0, 0.0, 12.0]
    };
    let mut bg = if selected { accent.alpha(0.15) } else { Color::TRANSPARENT };
    let mut hover_bg = if selected { accent.alpha(0.2) } else { pal.hover };
    if !s.glass_on {
        bg = pal.solidify_btn_bg(bg);
        hover_bg = pal.solidify_btn_hover(bg, hover_bg);
    }
    let mut b = row()
        .h(32.0)
        .px(12.0)
        .corners(corners)
        .fill(bg)
        .border(1.0, if selected { accent } else { modal_border })
        .hover(hover_bg)
        .items_center()
        .justify_center()
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            let ctx = s.ctx.clone();
            s.pages.music.music.set_desktop_lyrics_line_count(&ctx, count);
            persist_dl("desktopLyricsLineCount", json!(count));
            s.pages.music.music.emit_desktop_lyrics_data(&ctx);
        })
        .child(
            text(label.to_string())
                .font(ts(14.0, if selected { 700.0 } else { 400.0 }))
                .color(if selected { accent } else { sub_color }),
        );
    if !left_side {
        b = b.ml(-1.0);
    }
    b
}

pub fn overlay(s: &AppState) -> Option<El> {
    if s.global_modal.as_deref() != Some("desktop-lyrics-settings") {
        return None;
    }
    Some(modal_with_state(true, s, |s: &mut AppState, _tx: &mut Tx| {
        s.global_modal = None;
        s.open_select = None;
    }))
}

/// Shared modal body with explicit open state (also usable by local callers without `global_modal`).
/// When `is_open` is false returns a zero-size element so it never occupies layout.
pub fn modal_with_state(
    is_open: bool,
    s: &AppState,
    on_close: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    if !is_open {
        return el().size(0.0, 0.0);
    }

    let m = &s.pages.music.music;
    let pal = s.pal();
    let accent = pal.accent;
    let label_color = if s.dark { hex(0xFFFFFF) } else { hex(0x2D3748) };
    let sub_label_color = if s.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let modal_bg = if s.dark { hex(0x111111) } else { hex(0xFFFFFF) };
    let modal_border_color = if s.dark { hex(0x333333) } else { hex(0xE2E8F0) };

    let on_close_rc = Rc::new(on_close);
    let cb_outside = on_close_rc.clone();
    let cb_header = on_close_rc.clone();
    let cb_footer = on_close_rc.clone();

    // ── Left column ──
    let font_opts = build_font_options(s);
    let font_family_val = m.desktop_lyrics_font_family.clone();

    let font_select_row = row()
        .w_full()
        .items_start()
        .gap(8.0)
        .child(
            col().grow(1.0).min_w(0.0).child(ui::custom_select(
                "dl-font-family-select",
                &font_family_val,
                &font_opts,
                0.0,
                s,
                |s: &mut AppState, val: String, _tx: &mut Tx| {
                    let ctx = s.ctx.clone();
                    s.pages.music.music.set_desktop_lyrics_font_family(&ctx, &val);
                    persist_dl("desktopLyricsFontFamily", json!(val));
                    s.pages.music.music.emit_desktop_lyrics_data(&ctx);
                },
            )),
        )
        .child(outline_accent_btn(
            "导入字体",
            Some(icon(&crate::icons::Upload, 14.0).color(accent)),
            false,
            s,
            |_s: &mut AppState, tx: &mut Tx| {
                let opts = FileDialogOptions::new()
                    .filter("字体文件 (ttf/otf/woff/woff2)", &["ttf", "otf", "woff", "woff2"]);
                tx.open_file(opts, |s: &mut AppState, res: rune::FileDialogResult, _tx: &mut Tx| {
                    if let Ok(Some(path)) = res {
                        import_font_from_path(s, path);
                    }
                });
            },
        ));

    let font_block = col()
        .w_full()
        .items_start()
        .child(label_block(
            "字体",
            Some("选择歌词显示字体，跟随全局字体时留空"),
            label_color,
            sub_label_color,
        ))
        .child(font_select_row);

    // Font size (with live drag preview from drag_preview fraction).
    let display_size = s
        .drag_preview
        .get(FONT_SIZE_SLIDER_KEY)
        .map(|frac| {
            let raw = 24.0 + frac * (60.0 - 24.0);
            (((raw - 24.0) / 2.0).round() * 2.0 + 24.0) as i32
        })
        .unwrap_or(m.desktop_lyrics_font_size.round() as i32);

    let size_header = row()
        .w_full()
        .justify_between()
        .items_center()
        .mb(8.0)
        .child(text("字体大小".to_string()).font(ts(14.0, 500.0)).color(label_color))
        .child(text(format!("{display_size}px")).font(ts(12.0, 400.0)).color(sub_label_color));

    let size_row = row()
        .w_full()
        .items_center()
        .gap(8.0)
        .child(text("A".to_string()).font(ts(12.0, 400.0)).color(sub_label_color))
        .child(
            col().grow(1.0).min_w(0.0).child(ui::slider_step(
                FONT_SIZE_SLIDER_KEY,
                m.desktop_lyrics_font_size,
                24.0,
                60.0,
                2.0,
                s,
                |s: &mut AppState, v: f32, _tx: &mut Tx| {
                    let ctx = s.ctx.clone();
                    s.pages.music.music.set_desktop_lyrics_font_size(&ctx, v);
                    persist_dl("desktopLyricsFontSize", json!(v));
                    s.pages.music.music.emit_desktop_lyrics_data(&ctx);
                },
            )),
        )
        .child(text("A".to_string()).font(ts(16.0, 700.0)).color(sub_label_color));

    let size_block = col().w_full().items_start().child(size_header).child(size_row);

    let hl_hex = css_color_to_hex(&m.desktop_lyrics_highlight_color);
    let base_hex = css_color_to_hex(&m.desktop_lyrics_base_color);

    let colors_row = row()
        .w_full()
        .items_start()
        .gap(24.0)
        .child(
            col().grow(1.0).min_w(0.0).items_start()
                .child(text("高亮颜色（已唱）".to_string()).font(ts(14.0, 500.0)).color(label_color).mb(8.0))
                .child(crate::comp::color_picker::color_picker(
                    "dl-highlight-color",
                    &hl_hex,
                    false,
                    s,
                    |s: &mut AppState, hex_str: String, _tx: &mut Tx| {
                        let ctx = s.ctx.clone();
                        s.pages.music.music.set_desktop_lyrics_highlight_color(&ctx, &hex_str);
                        persist_dl("desktopLyricsHighlightColor", json!(hex_str));
                        s.pages.music.music.emit_desktop_lyrics_data(&ctx);
                    },
                )),
        )
        .child(
            col().grow(1.0).min_w(0.0).items_start()
                .child(text("底色（未唱）".to_string()).font(ts(14.0, 500.0)).color(label_color).mb(8.0))
                .child(crate::comp::color_picker::color_picker(
                    "dl-base-color",
                    &base_hex,
                    false,
                    s,
                    |s: &mut AppState, hex_str: String, _tx: &mut Tx| {
                        let ctx = s.ctx.clone();
                        s.pages.music.music.set_desktop_lyrics_base_color(&ctx, &hex_str);
                        persist_dl("desktopLyricsBaseColor", json!(hex_str));
                        s.pages.music.music.emit_desktop_lyrics_data(&ctx);
                    },
                )),
        );

    let line_count_block = col()
        .w_full()
        .items_start()
        .child(text("显示行数".to_string()).font(ts(14.0, 500.0)).color(label_color).mb(8.0))
        .child(
            row()
                .w_full()
                .items_center()
                .child(line_count_btn("单行（仅当前句）", m.desktop_lyrics_line_count == 1, true, s, 1))
                .child(line_count_btn("双行（当前+下一句）", m.desktop_lyrics_line_count == 2, false, s, 2)),
        );

    let left_col = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(12.0)
        .child(font_block)
        .child(size_block)
        .child(colors_row)
        .child(line_count_block);

    // ── Right column ──
    let show_tr_switch_row = row()
        .w_full()
        .justify_between()
        .items_center()
        .child(
            col().items_start()
                .child(text("显示翻译".to_string()).font(ts(14.0, 500.0)).color(label_color))
                .child(text("在歌词下方显示翻译内容".to_string()).font(ts(12.0, 400.0)).color(sub_label_color)),
        )
        .child(ui::theme_switch_sized(
            "dl-show-translation",
            ThemeSwitchSize::Lg,
            m.desktop_lyrics_show_translation,
            s,
            |s: &mut AppState, on: bool, _tx: &mut Tx| {
                let ctx = s.ctx.clone();
                s.pages.music.music.set_desktop_lyrics_show_translation(&ctx, on);
                persist_dl("desktopLyricsShowTranslation", json!(on));
                s.pages.music.music.emit_desktop_lyrics_data(&ctx);
            },
        ));

    let hide_unlock_switch_row = row()
        .w_full()
        .justify_between()
        .items_center()
        .child(
            col().items_start()
                .child(text("隐藏解锁按钮".to_string()).font(ts(14.0, 500.0)).color(label_color))
                .child(text("锁定歌词后不显示解锁按钮".to_string()).font(ts(12.0, 400.0)).color(sub_label_color)),
        )
        .child(ui::theme_switch_sized(
            "dl-hide-unlock-btn",
            ThemeSwitchSize::Lg,
            m.desktop_lyrics_hide_unlock_btn,
            s,
            |s: &mut AppState, on: bool, _tx: &mut Tx| {
                let ctx = s.ctx.clone();
                s.pages.music.music.set_desktop_lyrics_hide_unlock_btn(&ctx, on);
                persist_dl("desktopLyricsHideUnlockBtn", json!(on));
                s.pages.music.music.emit_desktop_lyrics_data(&ctx);
            },
        ));

    let hotkey_val = load_saved_hotkey();
    let mut hotkey_row = row().w_full().items_center().gap(8.0).child(
        col().grow(1.0).min_w(0.0).child(crate::comp::recorders::hotkey_recorder(
            "dl-unlock-hotkey",
            &hotkey_val,
            s,
            |s: &mut AppState, val: String, _tx: &mut Tx| {
                save_lyrics_hotkey(s, &val);
            },
        )),
    );
    if !hotkey_val.is_empty() {
        hotkey_row = hotkey_row.child(
            row()
                .h(32.0)
                .px(10.0)
                .radius(8.0).continuous_corners()
                .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
                .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
                .items_center()
                .gap(6.0)
                .on_press(|s: &mut AppState, _tx: &mut Tx| save_lyrics_hotkey(s, ""))
                .child(icon(&crate::icons::Eraser, 14.0).color(sub_label_color))
                .child(text("清除".to_string()).font(ts(14.0, 400.0)).color(sub_label_color)),
        );
    }

    let hotkey_block = col()
        .w_full()
        .items_start()
        .child(label_block(
            "解锁按钮热键",
            Some("按下可切换解锁按钮的显示/隐藏，可留空"),
            label_color,
            sub_label_color,
        ))
        .child(hotkey_row);

    let pos_block = col()
        .w_full()
        .items_start()
        .child(text("窗口位置".to_string()).font(ts(14.0, 500.0)).color(label_color).mb(8.0))
        .child(outline_accent_btn(
            "复位到屏幕中央",
            Some(icon(&crate::icons::LocateFixed, 14.0).color(accent)),
            true,
            s,
            |_s: &mut AppState, _tx: &mut Tx| {
                crate::api::call_bg("center_lyrics_window", json!({}));
            },
        ));

    let right_col = col()
        .grow(1.0)
        .min_w(0.0)
        .gap(12.0)
        .child(show_tr_switch_row)
        .child(hide_unlock_switch_row)
        .child(hotkey_block)
        .child(pos_block);

    let two_cols = row()
        .w_full()
        .items_start()
        .gap(24.0)
        .child(left_col)
        .child(el().w(1.0).self_stretch().fill(modal_border_color))
        .child(right_col);

    let body_inner = col().w_full().pb(8.0).child(two_cols);

    let body_scroll = col()
        .w_full()
        .pl(24.0)
        .pr(16.0)
        .py(8.0)
        .shrink()
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: false })
        .child(body_inner);

    let header = row()
        .w_full()
        .px(24.0)
        .pt(24.0)
        .pb(16.0)
        .items_center()
        .justify_between()
        .child(text("桌面歌词设置".to_string()).font(ts(18.0, 700.0)).color(label_color))
        .child(
            row()
                .size(32.0, 32.0)
                .radius(8.0).continuous_corners()
                .center()
                .fill(Color::TRANSPARENT)
                .hover(pal.hover)
                .on_press(move |s: &mut AppState, tx: &mut Tx| (*cb_header)(s, tx))
                .child(icon(&crate::icons::X, 20.0).color(label_color)),
        );

    let footer = row()
        .w_full()
        .justify_end()
        .px(24.0)
        .pb(24.0)
        .pt(12.0)
        .child(
            row()
                .h(36.0)
                .px(14.0)
                .radius(8.0).continuous_corners()
                .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
                .hover(if s.glass_on { accent.alpha(0.10) } else { pal.solidify_btn_hover(pal.solid_btn_bg(), accent.alpha(0.10)) })
                .items_center()
                .justify_center()
                .on_press(move |s: &mut AppState, tx: &mut Tx| (*cb_footer)(s, tx))
                .child(text("完成".to_string()).font(ts(14.0, 500.0)).color(accent)),
        );

    let card = col()
        .w(860.0)
        .max_w_frac(0.92)
        .max_h_frac(0.70)
        .radius(R_3XL)
        .continuous_corners()
        .fill(modal_bg)
        .border(1.0, modal_border_color)
        .box_shadow(Shadow {
            x: 0.0,
            y: 24.0,
            blur: 60.0,
            spread: 0.0,
            color: rgba(0, 0, 0, 0.35),
            inset: false,
        })
        .transition(rune::Transition::opacity())
        .modal_tx(true, move |s: &mut AppState, tx: &mut Tx| (*cb_outside)(s, tx))
        .raise()
        .escape_band(rune::EscapeBand::MODAL)
        .child(header)
        .child(body_scroll)
        .child(footer);

    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.60))
        .inert();

    let layer = col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .center()
        .child(card);

    crate::ui::portal_modal(
        col()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .w_full()
            .h_full()
            .child(scrim)
            .child(layer),
    )
}
