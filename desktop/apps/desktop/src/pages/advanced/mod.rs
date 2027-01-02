//! 1:1 Rune port of `src/pages/AdvancedPage.tsx` (embedded inside SettingsPage `advanced` section, also exported standalone).

use std::sync::atomic::{AtomicBool, Ordering};

use rune::{col, icon, row, text, Color, Cx, El, TextEdit, Tx};

use crate::state::AppState;
use crate::theme::{hex, rgba, ts};
use crate::ui::{self, BtnSize, BtnVariant, ModalOpts};

use crate::pages::settings::common as c;

static PAWNIO_SYNC_PENDING: AtomicBool = AtomicBool::new(false);
static GAMES_SYNC_PENDING: AtomicBool = AtomicBool::new(false);
static STORAGE_SYNC_PENDING: AtomicBool = AtomicBool::new(false);

#[derive(Clone, Debug)]
pub struct GameEntry {
    pub id: String,
    pub name: String,
    pub process_names: Vec<String>,
    pub is_builtin: bool,
}

pub struct State {
    pub inited: bool,
    pub last_poll_at: f64,
    pub cache_size: u64,
    pub data_size: u64,
    pub clearing_cache: bool,
    pub clearing_data: bool,
    pub clear_data_confirm_open: bool,
    pub pawnio_installed: bool,
    pub pawnio_version: Option<String>,
    pub pawnio_checking: bool,
    pub pawnio_uninstalling: bool,
    pub pawnio_modal_open: bool,
    pub games: Vec<GameEntry>,
    pub edit_game_open: bool,
    pub game_name_edit: TextEdit,
    pub game_process_edit: TextEdit,
    pub saving_game: bool,
    pub media_keys_enabled: bool,
    pub island_external_enabled: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            last_poll_at: 0.0,
            cache_size: 0,
            data_size: 0,
            clearing_cache: false,
            clearing_data: false,
            clear_data_confirm_open: false,
            pawnio_installed: false,
            pawnio_version: None,
            pawnio_checking: true,
            pawnio_uninstalling: false,
            pawnio_modal_open: false,
            games: Vec::new(),
            edit_game_open: false,
            game_name_edit: TextEdit::default(),
            game_process_edit: TextEdit::default(),
            saving_game: false,
            media_keys_enabled: true,
            island_external_enabled: false,
        }
    }
}

fn force_bool(v: &serde_json::Value) -> bool {
    v.as_bool().unwrap_or_else(|| v.as_str() == Some("true") || v.as_i64() == Some(1))
}

fn format_size(bytes: u64) -> String {
    if bytes == 0 {
        return "0 B".to_string();
    }
    let units = ["B", "KB", "MB", "GB", "TB"];
    let mut v = bytes as f64;
    let mut i = 0usize;
    while v >= 1024.0 && i < units.len() - 1 {
        v /= 1024.0;
        i += 1;
    }
    if v >= 100.0 {
        format!("{v:.0} {}", units[i])
    } else {
        format!("{v:.1} {}", units[i])
    }
}

fn strip_exe_suffix(name: &str) -> String {
    if name.to_ascii_lowercase().ends_with(".exe") {
        name[..name.len() - 4].to_string()
    } else {
        name.to_string()
    }
}

fn refresh_sizes(s: &mut AppState) {
    crate::api::spawn_call("adv.sizes", "get_storage_sizes", serde_json::json!({}));
    let _ = s;
}

fn refresh_pawnio_cmd(s: &mut AppState) {
    s.pages.advanced.pawnio_checking = true;
    crate::api::spawn_call("adv.pawnio", "check_pawnio_status", serde_json::json!({}));
}

fn refresh_games(s: &mut AppState) {
    crate::api::spawn_call("adv.games", "get_game_filter_status", serde_json::json!({}));
    let _ = s;
}

fn trigger_add_game_dialog() {
    std::thread::spawn(|| {
        let picked = rfd::FileDialog::new()
            .add_filter("exe", &["exe"])
            .add_filter("all", &["*"])
            .pick_file();
        let path_str = picked.map(|p| p.to_string_lossy().to_string());
        c::push_inbox("adv.pick_exe", serde_json::json!(path_str));
    });
}

fn on_pawnio_close(s: &mut AppState, _tx: &mut Tx) {
    s.pages.advanced.pawnio_modal_open = false;
}

fn on_pawnio_success(s: &mut AppState, _tx: &mut Tx) {
    refresh_pawnio_cmd(s);
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let st = &s.pages.advanced;
    let pal = s.pal();
    let title_c = c::title_color(&pal);
    let label_c = c::label_color(&pal);
    let sub_c = c::sub_label_color(&pal);
    let divider_c = c::card_border(&pal);
    let active_color = s.accent;
    let accent_fg = c::contrast_color_for(s.accent);
    let accent_border = c::accent_border(s);
    let store_build = c::is_store_build();

    if st.clearing_cache || st.pawnio_checking || st.pawnio_uninstalling || st.clearing_data || st.saving_game {
        c::keep_spinning(cx);
    }

    let mut root = col().w_full().min_w(0.0);
    root = root.child(crate::widgets::adaptive_page_title(
        text(c::tr("settings.advanced.label", "高级")).font(ts(18.0, 700.0)),
        s,
        title_c,
    ).mb(24.0));

    // ── PawnIO card (商店版隐藏) ──
    if !store_build {
        let mut top_row = row().w_full().items_center().gap(16.0);
        let badge: El = if st.pawnio_checking {
            rune::el().size(0.0, 0.0)
        } else if st.pawnio_installed {
            let ver = st.pawnio_version.as_deref().map(|v| format!(" v{v}")).unwrap_or_default();
            c::pill_badge(&format!("{}{}", c::tr("settings.pawnio.installed", "已安装"), ver), active_color, accent_fg, 12.0, 10.0)
        } else {
            c::pill_badge(&c::tr("settings.pawnio.notInstalled", "未安装"), if pal.dark { rgba(255, 255, 255, 0.16) } else { hex(0xA0AEC0) }, Color::WHITE, 12.0, 10.0)
        };

        let name_row = row().items_center().gap(8.0)
            .child(text(c::tr("settings.pawnio.label", "PawnIO")).font(ts(14.0, 500.0)).color(sub_c))
            .child(badge);

        top_row = top_row.child(
            col().grow(1.0).min_w(0.0).gap(2.0)
                .child(name_row)
                .child(text(c::tr("settings.pawnio.descriptionShort", "可选内核级驱动，提供 CPU 温度、风扇转速等更详细的硬件信息。")).font(ts(14.0, 400.0)).color(sub_c).wrap()),
        );
        if st.pawnio_checking {
            top_row = top_row.child(c::loading_spinner(16.0, active_color));
        }

        let mut btns = row().items_center().gap(12.0);
        if st.pawnio_installed {
            btns = btns.child(
                ui::Button::new(c::tr("settings.pawnio.refresh", "刷新状态"))
                    .variant(BtnVariant::Accent)
                    .size(BtnSize::Sm)
                    .icon(if st.pawnio_checking { c::loading_spinner(14.0, accent_fg) } else { icon(&crate::icons::LuRefreshCw, 14.0).color(accent_fg) })
                    .disabled(st.pawnio_checking)
                    .build(s, |s: &mut AppState, _tx: &mut Tx| {
                        refresh_pawnio_cmd(s);
                    }),
            );
            btns = btns.child(pawnio_action_btn(&c::tr("settings.pawnio.uninstall", "卸载驱动"), true, st.pawnio_uninstalling, accent_border, label_c, s));
        } else {
            btns = btns.child(pawnio_action_btn(&c::tr("settings.pawnio.install", "安装 PawnIO 驱动"), false, false, accent_border, label_c, s));
        }

        let card_body = col().w_full().gap(16.0)
            .child(top_row)
            .child(rune::el().w_full().h(1.0).fill(divider_c))
            .child(btns);
        root = root.child(c::glass_card_pad(card_body, 16.0, 16.0, s).mb(16.0));
    }

    // ── 清除缓存 / 数据 ──
    {
        let cache_row = row().w_full().items_center().gap(16.0)
            .child(
                col().grow(1.0).min_w(0.0).gap(2.0)
                    .child(text(c::tr("settings.advanced.cacheTitle", "清除缓存")).font(ts(14.0, 600.0)).color(label_c))
                    .child(text(format!("{} · {}", c::tr("settings.advanced.cacheDesc", "图标等缓存文件，可自动重建"), format_size(st.cache_size))).font(ts(12.0, 400.0)).color(sub_c).wrap()),
            )
            .child(
                ui::Button::new(c::tr("settings.advanced.clearCache", "清除"))
                    .variant(BtnVariant::Accent)
                    .size(BtnSize::Sm)
                    .icon(if st.clearing_cache { c::loading_spinner(14.0, accent_fg) } else { icon(&crate::icons::LuTrash2, 14.0).color(accent_fg) })
                    .disabled(st.clearing_cache)
                    .build(s, |s: &mut AppState, _tx: &mut Tx| {
                        if !s.pages.advanced.clearing_cache {
                            s.pages.advanced.clearing_cache = true;
                            crate::api::spawn_call("adv.clear_cache", "clear_cache", serde_json::json!({}));
                        }
                    }),
            );

        let data_row = row().w_full().items_center().gap(16.0)
            .child(
                col().grow(1.0).min_w(0.0).gap(2.0)
                    .child(text(c::tr("settings.advanced.dataTitle", "清除数据")).font(ts(14.0, 600.0)).color(label_c))
                    .child(text(format!("{} · {}", c::tr("settings.advanced.dataDesc", "全部数据，重置所有设置"), format_size(st.data_size))).font(ts(12.0, 400.0)).color(sub_c).wrap()),
            )
            .child(
                ui::Button::new(c::tr("settings.advanced.clearData", "重置"))
                    .variant(BtnVariant::Accent)
                    .size(BtnSize::Sm)
                    .icon(icon(&crate::icons::LuTrash2, 14.0).color(accent_fg))
                    .disabled(st.clearing_data)
                    .build(s, |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.advanced.clear_data_confirm_open = true;
                    }),
            );

        let card_body = col().w_full().gap(16.0)
            .child(cache_row)
            .child(rune::el().w_full().h(1.0).fill(divider_c))
            .child(data_row);
        root = root.child(c::glass_card_pad(card_body, 16.0, 16.0, s).mb(16.0));
    }

    // ── 键盘媒体键 / 灵动岛桌面显示 ──
    root = root.child(c::glass_card_pad(
        c::switch_row(
            "adv-media-keys",
            c::tr("settings.advanced.mediaKeysTitle", "键盘媒体键控制音乐（SMTC）"),
            Some(c::tr("settings.advanced.mediaKeysDesc", "关闭后同时停用系统媒体会话（SMTC）：音量浮层/锁屏不再显示新境盒，媒体键交还给其他软件")),
            st.media_keys_enabled,
            true,
            ui::ThemeSwitchSize::Md,
            0.0,
            0.0,
            s,
            |s: &mut AppState, _v: bool, _tx: &mut Tx| handle_media_keys_toggle(s),
        ),
        16.0, 12.0, s,
    ).mb(16.0));

    root = root.child(c::glass_card_pad(
        c::switch_row(
            "adv-island-external",
            c::tr("settings.advanced.islandExternalTitle", "灵动岛显示在桌面上"),
            Some(c::tr("settings.advanced.islandExternalDesc", "开启后提示与播放岛移出主窗口，固定显示在屏幕顶部中央；主窗口隐藏到托盘后仍然可见，光标不在岛体上时自动鼠标穿透")),
            st.island_external_enabled,
            true,
            ui::ThemeSwitchSize::Md,
            0.0,
            0.0,
            s,
            |s: &mut AppState, _v: bool, _tx: &mut Tx| handle_island_external_toggle(s),
        ),
        16.0, 12.0, s,
    ).mb(16.0));

    // ── 滤镜游戏名单 ──
    {
        let custom_games: Vec<&GameEntry> = st.games.iter().filter(|g| !g.is_builtin).collect();
        let builtin_count = st.games.len().saturating_sub(custom_games.len());
        let header = row().w_full().items_center().gap(16.0)
            .child(
                col().grow(1.0).min_w(0.0).gap(2.0)
                    .child(text(c::tr("settings.advanced.gameListTitle", "滤镜游戏名单")).font(ts(14.0, 600.0)).color(label_c))
                    .child(text(c::trf("settings.advanced.builtinCount", "内置 {{count}} 款", &[("count", &builtin_count.to_string())])).font(ts(12.0, 400.0)).color(sub_c)),
            )
            .child(
                ui::Button::new(c::tr("settings.advanced.addGame", "添加游戏"))
                    .variant(BtnVariant::Accent)
                    .size(BtnSize::Sm)
                    .icon(icon(&crate::icons::LuPlus, 14.0).color(accent_fg))
                    .build(s, |s: &mut AppState, _tx: &mut Tx| {
                        let _ = s;
                        trigger_add_game_dialog();
                    }),
            );

        let mut body = col().w_full().gap(16.0)
            .child(header)
            .child(rune::el().w_full().h(1.0).fill(divider_c));

        if custom_games.is_empty() {
            body = body.child(text(c::tr("settings.advanced.noCustomGame", "暂无自定义游戏")).font(ts(14.0, 400.0)).color(sub_c));
        } else {
            let mut list = col().w_full().gap(8.0);
            for g in custom_games {
                let gid = g.id.clone();
                let row_el = row().w_full().items_center().gap(12.0)
                    .child(
                        col().grow(1.0).min_w(0.0)
                            .child(text(g.name.clone()).font(ts(14.0, 500.0)).color(label_c).wrap())
                            .child(text(g.process_names.join(", ")).font(ts(12.0, 400.0)).color(sub_c).wrap()),
                    )
                    .child(
                        row()
                            .h(24.0)
                            .px(8.0)
                            .radius(999.0)
                            .items_center()
                            .justify_center()
                            .gap(6.0)
                            .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
                            .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
                            .on_press(move |_s: &mut AppState, _tx: &mut Tx| {
                                crate::api::spawn_call("adv.remove_game", "remove_custom_game", serde_json::json!({ "id": gid }));
                            })
                            .child(icon(&crate::icons::LuTrash2, 13.0).color(sub_c))
                            .child(text(c::tr("settings.advanced.removeGame", "删除")).font(ts(12.0, 500.0)).color(sub_c)),
                    );
                list = list.child(row_el);
            }
            body = body.child(list);
        }
        root = root.child(c::glass_card_pad(body, 16.0, 16.0, s).mb(16.0));
    }

    // ── 弹窗 ──
    if st.clear_data_confirm_open {
        let cancel_cb = |s: &mut AppState, _tx: &mut Tx| { s.pages.advanced.clear_data_confirm_open = false; };
        let confirm_cb = |s: &mut AppState, _tx: &mut Tx| {
            s.pages.advanced.clear_data_confirm_open = false;
            s.pages.advanced.clearing_data = true;
            crate::api::spawn_call("adv.clear_data", "clear_data", serde_json::json!({}));
        };
        root = root.child(ui::confirm_dialog(
            &c::tr("settings.advanced.clearDataConfirmTitle", "确认清除数据"),
            &c::tr("settings.advanced.clearDataConfirm", "将清除全部数据并重置所有设置，此操作不可撤销。确认重置？"),
            &c::tr("settings.advanced.cancel", "取消"),
            &c::tr("settings.advanced.confirmReset", "确认重置"),
            false,
            s,
            confirm_cb,
            cancel_cb,
        ));
    }

    if st.edit_game_open {
        let name_ok = !st.game_name_edit.text.trim().is_empty();
        let proc_ok = !st.game_process_edit.text.trim().is_empty();
        let modal_bg = pal.solid_modal_bg();
        let input_fill = c::mix_over(modal_bg, s.accent, if pal.dark { 0.16 } else { 0.10 });

        let body = col().w_full().gap(12.0).py(8.0)
            .child(
                col().w_full().gap(4.0)
                    .child(text(c::tr("settings.advanced.nameLabel", "游戏名称")).font(ts(12.0, 400.0)).color(sub_c))
                    .child(c::themed_input(
                        "adv-game-name", &st.game_name_edit, "", 0.0, 40.0, 12.0, 12.0, 16.0,
                        input_fill, accent_border, s.accent, label_c, sub_c,
                        game_name_edit_mut,
                        Some(Box::new(|s: &mut AppState, _tx: &mut Tx| { let _ = s.pages.advanced.game_name_edit.text.len(); })),
                        None,
                        s,
                    )),
            )
            .child(
                col().w_full().gap(4.0)
                    .child(text(c::tr("settings.advanced.processLabel", "进程名")).font(ts(12.0, 400.0)).color(sub_c))
                    .child(c::themed_input(
                        "adv-game-process", &st.game_process_edit, "", 0.0, 40.0, 12.0, 12.0, 16.0,
                        input_fill, accent_border, s.accent, label_c, sub_c,
                        game_proc_edit_mut,
                        Some(Box::new(|s: &mut AppState, _tx: &mut Tx| { let _ = s.pages.advanced.game_process_edit.text.len(); })),
                        None,
                        s,
                    )),
            );

        let cancel_btn = c::BtnBuilder::new(&c::tr("settings.advanced.cancel", "取消"), c::BtnKind::Ghost, "sm")
            .build(s, |s: &mut AppState, _tx: &mut Tx| {
                s.pages.advanced.edit_game_open = false;
            });
        let cancel_btn = if !s.glass_on {
            cancel_btn.fill(pal.solid_btn_bg()).hover(pal.solid_btn_hover())
        } else {
            cancel_btn
        };
        let save_btn = c::BtnBuilder::new(&c::tr("settings.advanced.save", "保存"), c::BtnKind::AccentSolid, "sm")
            .disabled(!name_ok || !proc_ok || st.saving_game)
            .loading(st.saving_game)
            .build(s, save_game_on_press);
        let save_btn = if !s.glass_on {
            let bg = pal.solidify_btn_bg(s.accent);
            save_btn.fill(bg).hover(pal.solidify_btn_hover(bg, s.accent.alpha(0.85)))
        } else {
            save_btn
        };
        let footer = row().w_full().justify_end().gap(12.0)
            .child(cancel_btn)
            .child(save_btn);

        root = root.child(ui::modal_styled(
            &c::tr("settings.advanced.addGame", "添加游戏"),
            body,
            Some(footer),
            s,
            ModalOpts { max_w: 448.0, ..Default::default() },
            |s: &mut AppState, _tx: &mut Tx| { s.pages.advanced.edit_game_open = false; },
        ));
    }

    if !store_build {
        root = root.child(crate::comp::pawnio::pawnio_modal(
            st.pawnio_modal_open,
            s,
            on_pawnio_close,
            on_pawnio_success,
        ));
    }

    root
}

fn save_game_on_press(s: &mut AppState, _tx: &mut Tx) {
    let name = s.pages.advanced.game_name_edit.text.trim().to_string();
    let proc_name = s.pages.advanced.game_process_edit.text.trim().to_string();
    if name.is_empty() || proc_name.is_empty() || s.pages.advanced.saving_game {
        return;
    }
    s.pages.advanced.saving_game = true;
    crate::api::spawn_call("adv.add_game", "add_custom_game", serde_json::json!({ "name": name, "processNames": [proc_name] }));
}

fn game_name_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.advanced.game_name_edit
}

fn game_proc_edit_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.advanced.game_process_edit
}

fn pawnio_action_btn(label: &str, uninstall: bool, loading: bool, accent_border: Color, label_c: Color, s: &AppState) -> El {
    let pal = s.pal();
    if uninstall {
        row()
            .h(32.0)
            .px(12.0)
            .radius(24.0)
            .continuous_corners()
            .border(1.0, accent_border)
            .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
            .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
            .items_center()
            .gap(6.0)
            .opacity(if loading { 0.45 } else { 1.0 })
            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                if !s.pages.advanced.pawnio_uninstalling {
                    s.pages.advanced.pawnio_uninstalling = true;
                    c::spawn_bg(async {
                        let res = crate::api::call("uninstall_pawnio_driver", serde_json::json!({})).await;
                        match res {
                            Ok(_) => {
                                let _ = crate::api::call("restart_monitor_process", serde_json::json!({})).await;
                                ("adv.uninstall_pawnio".to_string(), serde_json::json!({ "ok": true }))
                            }
                            Err(e) => ("adv.uninstall_pawnio".to_string(), serde_json::json!({ "ok": false, "err": e })),
                        }
                    });
                }
            })
            .child(if loading { c::loading_spinner(14.0, label_c) } else { icon(&crate::icons::LuTrash2, 14.0).color(label_c) })
            .child(text(label.to_string()).font(ts(14.0, 500.0)).color(label_c))
    } else {
        ui::Button::new(label.to_string())
            .variant(BtnVariant::Accent)
            .size(BtnSize::Sm)
            .icon(icon(&icons_download(), 14.0).color(pal.accent_fg))
            .build(s, |s: &mut AppState, _tx: &mut Tx| {
                s.pages.advanced.pawnio_modal_open = true;
            })
    }
}

fn icons_download() -> &'static rune::Icon {
    &crate::icons::Download
}

fn handle_media_keys_toggle(s: &mut AppState) {
    let new_value = !s.pages.advanced.media_keys_enabled;
    s.pages.advanced.media_keys_enabled = new_value;
    // MusicState setter persists `nexbox_media_keys_enabled` and invokes `set_media_keys_enabled`.
    s.pages.music.music.set_media_keys_enabled(new_value);
    if new_value {
        // Refresh SMTC after backend re-enables media key hooks (matches React's .then(refreshSmtc)).
        c::spawn_bg(async move {
            tokio::time::sleep(std::time::Duration::from_millis(180)).await;
            ("adv.media_keys_refresh".to_string(), serde_json::Value::Null)
        });
    }
}

fn handle_island_external_toggle(s: &mut AppState) {
    let new_value = !s.pages.advanced.island_external_enabled;
    s.pages.advanced.island_external_enabled = new_value;
    crate::api::write_setting("nexbox_island_external_window", &new_value);
    c::emit_changed("island:setting-changed", serde_json::json!({ "enabled": new_value }));
    c::spawn_bg(async move {
        let res = crate::api::call("set_dynamic_island_enabled", serde_json::json!({ "enabled": new_value })).await;
        match res {
            Ok(_) => ("adv.island_done".to_string(), serde_json::json!({ "enabled": new_value, "ok": true })),
            Err(e) => ("adv.island_done".to_string(), serde_json::json!({ "enabled": new_value, "ok": false, "err": e })),
        }
    });
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;
    static ADV_SYNC_ONCE: std::sync::Once = std::sync::Once::new();
    ADV_SYNC_ONCE.call_once(|| {
        let _ = s.listen("pawnio-driver-changed", |_s, _p| {
            PAWNIO_SYNC_PENDING.store(true, Ordering::Relaxed);
        });
        let _ = s.listen("game-filter-status-changed", |_s, _p| {
            GAMES_SYNC_PENDING.store(true, Ordering::Relaxed);
        });
        let _ = s.listen("advanced-storage-changed", |_s, _p| {
            STORAGE_SYNC_PENDING.store(true, Ordering::Relaxed);
        });
    });
    if !s.pages.advanced.inited {
        s.pages.advanced.inited = true;

        if let Some(v) = crate::api::read_setting::<serde_json::Value>("nexbox_media_keys_enabled") {
            s.pages.advanced.media_keys_enabled = force_bool(&v);
        }
        if let Some(v) = crate::api::read_setting::<serde_json::Value>("nexbox_island_external_window") {
            s.pages.advanced.island_external_enabled = force_bool(&v);
        }
        refresh_sizes(s);
        refresh_pawnio_cmd(s);
        refresh_games(s);
        changed = true;
    }

    if PAWNIO_SYNC_PENDING.swap(false, Ordering::Relaxed) {
        refresh_pawnio_cmd(s);
        changed = true;
    }
    if GAMES_SYNC_PENDING.swap(false, Ordering::Relaxed) {
        refresh_games(s);
        changed = true;
    }
    if STORAGE_SYNC_PENDING.swap(false, Ordering::Relaxed) {
        refresh_sizes(s);
        changed = true;
    }

    if let Some(res) = s.take_query("adv.sizes") {
        if let Ok(v) = res {
            s.pages.advanced.cache_size = v.get("cache_size").and_then(|x| x.as_u64()).unwrap_or(0);
            s.pages.advanced.data_size = v.get("data_size").and_then(|x| x.as_u64()).unwrap_or(0);
            changed = true;
        }
    }
    if let Some(res) = s.take_query("adv.pawnio") {
        s.pages.advanced.pawnio_checking = false;
        match res {
            Ok(v) => {
                s.pages.advanced.pawnio_installed = v.get("installed").and_then(|x| x.as_bool()).unwrap_or(false);
                s.pages.advanced.pawnio_version = v.get("version").and_then(|x| x.as_str()).map(|s| s.to_string());
            }
            Err(_) => {
                s.pages.advanced.pawnio_installed = false;
                s.pages.advanced.pawnio_version = None;
            }
        }
        changed = true;
    }
    if let Some(res) = s.take_query("adv.games") {
        if let Ok(v) = res {
            if let Some(arr) = v.get("games").and_then(|x| x.as_array()) {
                s.pages.advanced.games = arr.iter().filter_map(|g| {
                    let id = g.get("id")?.as_str()?.to_string();
                    let name = g.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let process_names = g.get("process_names").and_then(|x| x.as_array())
                        .map(|a| a.iter().filter_map(|p| p.as_str().map(|s| s.to_string())).collect())
                        .unwrap_or_default();
                    let is_builtin = g.get("is_builtin").and_then(|x| x.as_bool()).unwrap_or(false);
                    Some(GameEntry { id, name, process_names, is_builtin })
                }).collect();
                changed = true;
            }
        }
    }
    if let Some(res) = s.take_query("adv.clear_cache") {
        s.pages.advanced.clearing_cache = false;
        match res {
            Ok(_) => {
                refresh_sizes(s);
                s.toast("success", c::tr("settings.advanced.cacheCleared", "已清除"));
            }
            Err(e) => {
                s.toast("error", format!("{}: {}", c::tr("settings.advanced.error", "操作失败"), e));
            }
        }
        changed = true;
    }
    if let Some(res) = s.take_query("adv.clear_data") {
        match res {
            Ok(_) => {
                s.toast("success", format!("{} {}", c::tr("settings.advanced.dataCleared", "已重置"), c::tr("settings.advanced.restarting", "正在重启应用…")));
                crate::api::call_bg("restart_app", serde_json::json!({}));
            }
            Err(e) => {
                s.pages.advanced.clearing_data = false;
                s.toast("error", format!("{}: {}", c::tr("settings.advanced.error", "操作失败"), e));
            }
        }
        changed = true;
    }
    if let Some(res) = s.take_query("adv.add_game") {
        s.pages.advanced.saving_game = false;
        match res {
            Ok(_) => {
                s.pages.advanced.edit_game_open = false;
                refresh_games(s);
                s.toast("success", c::tr("settings.advanced.gameAdded", "已添加"));
            }
            Err(e) => {
                s.toast("error", format!("{}: {}", c::tr("settings.advanced.error", "操作失败"), e));
            }
        }
        changed = true;
    }
    if let Some(res) = s.take_query("adv.remove_game") {
        match res {
            Ok(_) => {
                refresh_games(s);
                s.toast("success", c::tr("settings.advanced.gameRemoved", "已删除"));
            }
            Err(e) => {
                s.toast("error", format!("{}: {}", c::tr("settings.advanced.error", "操作失败"), e));
            }
        }
        changed = true;
    }

    for (tag, v) in c::drain_inbox_prefix("adv.") {
        match tag.as_str() {
            "adv.pick_exe" => {
                if let Some(path) = v.as_str() {
                    if !path.is_empty() {
                        let file_name = path.rsplit(['/', '\\']).next().unwrap_or(path);
                        let proc_name = strip_exe_suffix(file_name);
                        s.pages.advanced.game_name_edit = TextEdit::new(proc_name.clone());
                        s.pages.advanced.game_process_edit = TextEdit::new(proc_name);
                        s.pages.advanced.edit_game_open = true;
                        changed = true;
                    }
                }
            }
            "adv.uninstall_pawnio" => {
                s.pages.advanced.pawnio_uninstalling = false;
                if v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false) {
                    s.pages.advanced.pawnio_installed = false;
                    s.pages.advanced.pawnio_version = None;
                    s.toast("success", c::tr("settings.pawnio.uninstalled", "已卸载"));
                } else {
                    let err = v.get("err").and_then(|x| x.as_str()).unwrap_or("");
                    s.toast("error", format!("{}: {}", c::tr("settings.pawnio.error", "操作失败"), err));
                }
                changed = true;
            }
            "adv.media_keys_refresh" => {
                if s.pages.advanced.media_keys_enabled {
                    let ctx = s.ctx.clone();
                    s.pages.music.music.refresh_smtc(&ctx);
                }
            }
            "adv.island_done" => {
                let ok = v.get("ok").and_then(|x| x.as_bool()).unwrap_or(false);
                let enabled = v.get("enabled").and_then(|x| x.as_bool()).unwrap_or(false);
                if !ok {
                    let err = v.get("err").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let revert = !enabled;
                    s.pages.advanced.island_external_enabled = revert;
                    crate::api::write_setting("nexbox_island_external_window", &revert);
                    c::emit_changed("island:setting-changed", serde_json::json!({ "enabled": revert }));
                    s.toast("error", format!("{}: {}", c::tr("settings.advanced.error", "操作失败"), err));
                    changed = true;
                }
            }
            _ => {}
        }
    }

    let st = &s.pages.advanced;
    if st.clearing_cache || st.pawnio_checking || st.pawnio_uninstalling || st.clearing_data || st.saving_game {
        tx.wake_at_unix(c::unix_ms_now() + 50);
        changed = true;
    }

    let prev = s.pages.advanced.last_poll_at;
    s.pages.advanced.last_poll_at = now;
    if prev > 0.0 && now - prev > 2.0 {
        refresh_pawnio_cmd(s);
        refresh_games(s);
        refresh_sizes(s);
        changed = true;
    }

    changed
}
