//! 1:1 port of `HotkeySettings` from `src/pages/SettingsPage.tsx`.

use std::collections::HashMap;

use rune::{col, row, Cx, El, Tx};

use crate::state::AppState;
use crate::{comp, ui};

use super::common as c;

struct HkDef {
    id: &'static str,
    get_hk_cmd: &'static str,
    set_hk_cmd: &'static str,
    get_en_cmd: &'static str,
    set_en_cmd: &'static str,
    hk_store_key: &'static str,
    en_store_key: &'static str,
    default_hk: &'static str,
    default_en: bool,
    label_key: &'static str,
    label_fallback: &'static str,
    desc_key: &'static str,
    desc_fallback: &'static str,
    mouse: bool,
}

static HK_DEFS: [HkDef; 7] = [
    HkDef {
        id: "overlay",
        get_hk_cmd: "get_overlay_hotkey", set_hk_cmd: "set_overlay_hotkey",
        get_en_cmd: "get_overlay_hotkey_enabled", set_en_cmd: "set_overlay_hotkey_enabled",
        hk_store_key: "overlay-hotkey", en_store_key: "overlay-hotkey-enabled",
        default_hk: "Shift+F10", default_en: true,
        label_key: "hotkeySettings.overlayToggle", label_fallback: "切换悬浮框",
        desc_key: "hotkeySettings.overlayToggleDesc", desc_fallback: "使用快捷键显示或隐藏悬浮框",
        mouse: false,
    },
    HkDef {
        id: "crosshair",
        get_hk_cmd: "get_crosshair_hotkey", set_hk_cmd: "set_crosshair_hotkey",
        get_en_cmd: "get_crosshair_hotkey_enabled", set_en_cmd: "set_crosshair_hotkey_enabled",
        hk_store_key: "crosshair-hotkey", en_store_key: "crosshair-hotkey-enabled",
        default_hk: "Shift+F9", default_en: true,
        label_key: "hotkeySettings.crosshairToggle", label_fallback: "切换准心",
        desc_key: "hotkeySettings.crosshairToggleDesc", desc_fallback: "使用快捷键显示或隐藏准心",
        mouse: false,
    },
    HkDef {
        id: "filter",
        get_hk_cmd: "get_filter_hotkey", set_hk_cmd: "set_filter_hotkey",
        get_en_cmd: "get_filter_hotkey_enabled", set_en_cmd: "set_filter_hotkey_enabled",
        hk_store_key: "filter-hotkey", en_store_key: "filter-hotkey-enabled",
        default_hk: "Shift+F8", default_en: true,
        label_key: "hotkeySettings.filterToggle", label_fallback: "切换滤镜",
        desc_key: "hotkeySettings.filterToggleDesc", desc_fallback: "使用快捷键开启或关闭滤镜",
        mouse: false,
    },
    HkDef {
        id: "autoclicker",
        get_hk_cmd: "get_autoclicker_hotkey", set_hk_cmd: "set_autoclicker_hotkey",
        get_en_cmd: "get_autoclicker_hotkey_enabled", set_en_cmd: "set_autoclicker_hotkey_enabled",
        hk_store_key: "autoclicker-hotkey", en_store_key: "autoclicker-hotkey-enabled",
        default_hk: "F8", default_en: false,
        label_key: "hotkeySettings.autoclickerToggle", label_fallback: "连点器热键开关",
        desc_key: "hotkeySettings.autoclickerToggleDesc", desc_fallback: "使用快捷键开始或停止连点（支持中键、侧键）",
        mouse: true,
    },
    HkDef {
        id: "music_prev",
        get_hk_cmd: "get_music_prev_hotkey", set_hk_cmd: "set_music_prev_hotkey",
        get_en_cmd: "get_music_prev_hotkey_enabled", set_en_cmd: "set_music_prev_hotkey_enabled",
        hk_store_key: "music-prev-hotkey", en_store_key: "music-prev-hotkey-enabled",
        default_hk: "Alt+[", default_en: true,
        label_key: "hotkeySettings.musicPrev", label_fallback: "上一曲",
        desc_key: "hotkeySettings.musicPrevDesc", desc_fallback: "使用快捷键切换到上一曲",
        mouse: false,
    },
    HkDef {
        id: "music_next",
        get_hk_cmd: "get_music_next_hotkey", set_hk_cmd: "set_music_next_hotkey",
        get_en_cmd: "get_music_next_hotkey_enabled", set_en_cmd: "set_music_next_hotkey_enabled",
        hk_store_key: "music-next-hotkey", en_store_key: "music-next-hotkey-enabled",
        default_hk: "Alt+]", default_en: true,
        label_key: "hotkeySettings.musicNext", label_fallback: "下一曲",
        desc_key: "hotkeySettings.musicNextDesc", desc_fallback: "使用快捷键切换到下一曲",
        mouse: false,
    },
    HkDef {
        id: "music_playpause",
        get_hk_cmd: "get_music_playpause_hotkey", set_hk_cmd: "set_music_playpause_hotkey",
        get_en_cmd: "get_music_playpause_hotkey_enabled", set_en_cmd: "set_music_playpause_hotkey_enabled",
        hk_store_key: "music-playpause-hotkey", en_store_key: "music-playpause-hotkey-enabled",
        default_hk: "Alt+Space", default_en: true,
        label_key: "hotkeySettings.musicPlayPause", label_fallback: "播放 / 暂停",
        desc_key: "hotkeySettings.musicPlayPauseDesc", desc_fallback: "使用快捷键播放或暂停音乐",
        mouse: false,
    },
];

fn find_def(id: &str) -> Option<&'static HkDef> {
    HK_DEFS.iter().find(|d| d.id == id)
}

pub struct HotkeyState {
    pub inited: bool,
    pub master_enabled: bool,
    pub values: HashMap<String, String>,
    pub committed_values: HashMap<String, String>,
    pub enabled: HashMap<String, bool>,
    pub committed_enabled: HashMap<String, bool>,
}

impl Default for HotkeyState {
    fn default() -> Self {
        let mut values = HashMap::new();
        let mut enabled = HashMap::new();
        for d in &HK_DEFS {
            values.insert(d.id.to_string(), d.default_hk.to_string());
            enabled.insert(d.id.to_string(), d.default_en);
        }
        Self {
            inited: false,
            master_enabled: true,
            committed_values: values.clone(),
            values,
            committed_enabled: enabled.clone(),
            enabled,
        }
    }
}

fn hk_card(inner: El, s: &AppState) -> El {
    c::glass_card_pad(inner, 16.0, 12.0, s).hover(c::accent_hover_fill(s))
}

fn single_hk_row(def: &HkDef, s: &AppState) -> El {
    let pal = s.pal();
    let id = def.id;
    let on = s.pages.settings.hotkeys.enabled.get(id).copied().unwrap_or(def.default_en);
    let val = s.pages.settings.hotkeys.values.get(id).cloned().unwrap_or_else(|| def.default_hk.to_string());

    let sw = ui::theme_switch(&format!("hk-en-{}", def.id), on, s, move |s: &mut AppState, v: bool, _tx: &mut Tx| {
        if let Some(d) = find_def(id) {
            s.pages.settings.hotkeys.enabled.insert(id.to_string(), v);
            crate::api::spawn_call(&format!("settings.hk_en_save.{id}"), d.set_en_cmd, serde_json::json!({ "enabled": v }));
        }
    });

    let rec_key = format!("settings-hk-{}", def.id);
    let rec = if def.mouse {
        comp::recorders::mouse_hotkey_recorder(&rec_key, &val, s, move |s: &mut AppState, new_val: String, _tx: &mut Tx| {
            if let Some(d) = find_def(id) {
                s.pages.settings.hotkeys.values.insert(id.to_string(), new_val.clone());
                crate::api::spawn_call(&format!("settings.hk_save.{id}"), d.set_hk_cmd, serde_json::json!({ "shortcut": new_val }));
            }
        })
    } else {
        comp::recorders::hotkey_recorder(&rec_key, &val, s, move |s: &mut AppState, new_val: String, _tx: &mut Tx| {
            if let Some(d) = find_def(id) {
                s.pages.settings.hotkeys.values.insert(id.to_string(), new_val.clone());
                crate::api::spawn_call(&format!("settings.hk_save.{id}"), d.set_hk_cmd, serde_json::json!({ "shortcut": new_val }));
            }
        })
    };

    row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(12.0)
        .child(c::label_desc_col(
            c::tr(def.label_key, def.label_fallback),
            Some(c::tr(def.desc_key, def.desc_fallback)),
            500.0,
            &pal,
            c::sub_label_color(&pal),
        ))
        .child(row().items_center().gap(12.0).child(sw).child(rec))
}

pub(crate) fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let mut root = col().w_full().min_w(0.0);
    root = root.child(c::page_title(&c::tr("hotkeySettings.title", "热键设置"), &s.pal()));

    // 全部热键总开关 (size="lg" ThemeSwitch)
    root = root.child(
        col().w_full().mb(24.0).child(hk_card(
            c::switch_row(
                "hk-master-switch",
                c::tr("hotkeySettings.masterToggle", "全部热键总开关"),
                Some(c::tr("hotkeySettings.masterToggleDesc", "关闭后所有全局热键将不生效")),
                s.pages.settings.hotkeys.master_enabled,
                true,
                ui::ThemeSwitchSize::Lg,
                0.0,
                0.0,
                s,
                |s: &mut AppState, v: bool, _tx: &mut Tx| {
                    s.pages.settings.hotkeys.master_enabled = v;
                    crate::api::spawn_call("settings.hk_master_save", "set_hotkeys_enabled_cmd", serde_json::json!({ "enabled": v }));
                },
            ),
            s,
        )),
    );

    let groups: [(&'static str, &'static str, &'static [usize]); 5] = [
        ("hotkeySettings.overlay", "悬浮框", &[0]),
        ("hotkeySettings.crosshair", "准心", &[1]),
        ("hotkeySettings.filter", "滤镜", &[2]),
        ("hotkeySettings.autoclicker", "连点器", &[3]),
        ("hotkeySettings.music", "音乐", &[4, 5, 6]),
    ];

    for (title_key, title_fb, indices) in groups {
        let mut body = col().w_full();
        for (pos, idx) in indices.iter().enumerate() {
            let row_el = single_hk_row(&HK_DEFS[*idx], s);
            if title_key == "hotkeySettings.music" {
                if pos + 1 < indices.len() {
                    body = body.child(row_el.mb(16.0));
                } else {
                    body = body.child(row_el);
                }
            } else {
                body = body.child(row_el);
            }
        }
        let group_body = hk_card_keep_hover(body, s);
        // Render card directly with mb=24 and sub-label above (same as card_group but preserving hk hover).
        let pal = s.pal();
        root = root.child(
            col()
                .w_full()
                .mb(24.0)
                .child(c::group_header(&c::tr(title_key, title_fb), None, &pal))
                .child(group_body),
        );
    }

    root
}

fn hk_card_keep_hover(inner: El, s: &AppState) -> El {
    hk_card(inner, s)
}

pub(crate) fn poll(s: &mut AppState, _now: f64, _tx: &mut Tx) -> bool {
    if !s.pages.settings.hotkeys.inited && s.pages.settings.active_section != "hotkeys" {
        return false;
    }
    let mut changed = false;
    if !s.pages.settings.hotkeys.inited {
        s.pages.settings.hotkeys.inited = true;
        for d in &HK_DEFS {
            crate::api::spawn_call(&format!("settings.hk_load.{}", d.id), d.get_hk_cmd, serde_json::json!({}));
            crate::api::spawn_call(&format!("settings.hk_en_load.{}", d.id), d.get_en_cmd, serde_json::json!({}));
        }
        crate::api::spawn_call("settings.hk_load.master", "get_hotkeys_enabled_cmd", serde_json::json!({}));
    }

    for d in &HK_DEFS {
        if let Some(res) = s.take_query(&format!("settings.hk_load.{}", d.id)) {
            if let Ok(v) = res {
                if let Some(st) = v.as_str() {
                    if !st.is_empty() {
                        s.pages.settings.hotkeys.values.insert(d.id.to_string(), st.to_string());
                        s.pages.settings.hotkeys.committed_values.insert(d.id.to_string(), st.to_string());
                        changed = true;
                    }
                }
            }
        }
        if let Some(res) = s.take_query(&format!("settings.hk_en_load.{}", d.id)) {
            if let Ok(v) = res {
                if let Some(b) = v.as_bool() {
                    s.pages.settings.hotkeys.enabled.insert(d.id.to_string(), b);
                    s.pages.settings.hotkeys.committed_enabled.insert(d.id.to_string(), b);
                    changed = true;
                }
            }
        }

        if let Some(res) = s.take_query(&format!("settings.hk_save.{}", d.id)) {
            match res {
                Ok(_) => {
                    if let Some(val) = s.pages.settings.hotkeys.values.get(d.id).cloned() {
                        s.pages.settings.hotkeys.committed_values.insert(d.id.to_string(), val.clone());
                        // Sync JsonStore cache with hotkey.rs's direct file write so later saves never revert it.
                        crate::api::write_setting(d.hk_store_key, &val);
                    }
                    s.toast("success", c::tr("hotkeySettings.saved", "快捷键已保存"));
                }
                Err(e) => {
                    if let Some(prev) = s.pages.settings.hotkeys.committed_values.get(d.id).cloned() {
                        s.pages.settings.hotkeys.values.insert(d.id.to_string(), prev);
                    }
                    if d.id.starts_with("music") {
                        s.toast("error", c::tr("hotkeySettings.saveFailed", "快捷键保存失败"));
                    } else {
                        s.toast("error", if e.is_empty() { c::tr("hotkeySettings.saveFailed", "快捷键保存失败") } else { e });
                    }
                }
            }
            changed = true;
        }

        if let Some(res) = s.take_query(&format!("settings.hk_en_save.{}", d.id)) {
            match res {
                Ok(_) => {
                    let val = s.pages.settings.hotkeys.enabled.get(d.id).copied().unwrap_or(d.default_en);
                    s.pages.settings.hotkeys.committed_enabled.insert(d.id.to_string(), val);
                    crate::api::write_setting(d.en_store_key, &val);
                }
                Err(_) => {
                    let prev = s.pages.settings.hotkeys.committed_enabled.get(d.id).copied().unwrap_or(d.default_en);
                    s.pages.settings.hotkeys.enabled.insert(d.id.to_string(), prev);
                }
            }
            changed = true;
        }
    }

    if let Some(res) = s.take_query("settings.hk_load.master") {
        if let Ok(v) = res {
            if let Some(b) = v.as_bool() {
                s.pages.settings.hotkeys.master_enabled = b;
                changed = true;
            }
        }
    }
    if let Some(res) = s.take_query("settings.hk_master_save") {
        match res {
            Ok(_) => {
                let v = s.pages.settings.hotkeys.master_enabled;
                crate::api::write_setting("hotkeys-enabled", &v);
            }
            Err(_) => {
                let cur = s.pages.settings.hotkeys.master_enabled;
                s.pages.settings.hotkeys.master_enabled = !cur;
            }
        }
        changed = true;
    }

    changed
}
