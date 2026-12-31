//! 1:1 Rune port of `src/pages/VacRepairPage.tsx`.

use std::collections::VecDeque;
use std::future::Future;
use std::sync::{LazyLock, Mutex};
use std::time::Duration;

use rune::{
    col, el, icon, row, text, Color, El, Family, ScrollSpec, Spring, TextStyle, Tx };
use serde::Deserialize;
use serde_json::{json, Value};

use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_MD};
use crate::widgets::{liquid_glass_card, page_header_mb, GlassCardOpts};
use crate::ui;

const MAX_CONSOLE_LINES: usize = 500;

#[derive(Clone, Debug, Default, Deserialize)]
pub struct VacRepairStatus {
    #[serde(default)]
    pub steam_installed: bool,
    #[serde(default)]
    pub steam_path: Option<String>,
    #[serde(default)]
    pub steam_bin_exists: bool,
    #[serde(default)]
    pub steam_running: bool,
    #[serde(default)]
    pub is_admin: bool,
}

pub struct State {
    pub inited: bool,
    pub status: Option<VacRepairStatus>,
    pub is_checking: bool,
    pub is_repairing: bool,
    pub repair_wait_status: bool,
    pub output: Vec<String>,
    pub console_need_scroll: bool,
    pub listener_ids: Vec<u64>,
    pub last_poll_at: f64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            status: None,
            is_checking: true,
            is_repairing: false,
            repair_wait_status: false,
            output: Vec::new(),
            console_need_scroll: false,
            listener_ids: Vec::new(),
            last_poll_at: 0.0,
        }
    }
}

static INBOX: LazyLock<Mutex<VecDeque<(String, Result<Value, String>)>>> =
    LazyLock::new(|| Mutex::new(VecDeque::new()));

fn inbox_push(tag: &str, res: Result<Value, String>) {
    if let Ok(mut q) = INBOX.lock() {
        q.push_back((tag.to_string(), res));
    }
    crate::api::wake_ui();
}

fn inbox_drain() -> Vec<(String, Result<Value, String>)> {
    if let Ok(mut q) = INBOX.lock() {
        q.drain(..).collect()
    } else {
        Vec::new()
    }
}

fn spawn_tagged<F>(tag: &str, fut: F)
where
    F: Future<Output = Result<Value, String>> + Send + 'static,
{
    let tag = tag.to_string();
    nexbox_lib::host::enter_tokio_runtime();
    tokio::spawn(async move {
        let res = fut.await;
        inbox_push(&tag, res);
    });
}

fn push_console_line(st: &mut State, line: String) {
    st.output.push(line);
    if st.output.len() > MAX_CONSOLE_LINES {
        let excess = st.output.len() - MAX_CONSOLE_LINES;
        st.output.drain(..excess);
    }
    st.console_need_scroll = true;
}

fn refresh_status(s: &mut AppState) {
    s.pages.vac_repair.is_checking = true;
    spawn_tagged("vac.status", async {
        crate::api::call("get_vac_repair_status", json!({})).await
    });
}

fn start_repair(s: &mut AppState) {
    let can_repair = s
        .pages
        .vac_repair
        .status
        .as_ref()
        .map(|st| st.steam_installed && st.steam_bin_exists)
        .unwrap_or(false);
    if !can_repair || s.pages.vac_repair.is_checking || s.pages.vac_repair.is_repairing {
        return;
    }
    s.pages.vac_repair.is_repairing = true;
    s.pages.vac_repair.output.clear();
    spawn_tagged("vac.run", async {
        crate::api::call("run_vac_repair", json!({})).await
    });
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    let mut changed = false;
    let prev_poll_at = s.pages.vac_repair.last_poll_at;
    s.pages.vac_repair.last_poll_at = now;

    if !s.pages.vac_repair.inited {
        s.pages.vac_repair.inited = true;

        let id_out = s.listen("vac-repair-output", |s: &mut AppState, p: &Value| {
            let line = match p {
                Value::String(v) => v.clone(),
                other => other.to_string(),
            };
            push_console_line(&mut s.pages.vac_repair, line);
        });
        let id_done = s.listen("vac-repair-done", |s: &mut AppState, _p: &Value| {
            let line = format!(">>> {}", t("vacRepair.doneLine"));
            push_console_line(&mut s.pages.vac_repair, line);
            s.pages.vac_repair.is_repairing = false;
            refresh_status(s);
        });
        s.pages.vac_repair.listener_ids.push(id_out);
        s.pages.vac_repair.listener_ids.push(id_done);

        refresh_status(s);
        changed = true;
    } else if prev_poll_at > 0.0 && now - prev_poll_at > 2.0 {
        refresh_status(s);
        changed = true;
    }

    for (tag, res) in inbox_drain() {
        changed = true;
        match tag.as_str() {
            "vac.status" => {
                s.pages.vac_repair.is_checking = false;
                if s.pages.vac_repair.repair_wait_status {
                    s.pages.vac_repair.repair_wait_status = false;
                    s.pages.vac_repair.is_repairing = false;
                }
                match res {
                    Ok(v) => {
                        if let Ok(st) = serde_json::from_value::<VacRepairStatus>(v) {
                            s.pages.vac_repair.status = Some(st);
                        }
                    }
                    Err(e) => {
                        let title = t("vacRepair.checkFailed");
                        s.toast("error", format!("{title}\n{e}"));
                    }
                }
            }
            "vac.run" => match res {
                Ok(_) => {
                    let title = t("vacRepair.repairDone");
                    let desc = t("vacRepair.repairDoneDesc");
                    s.toast("success", format!("{title}\n{desc}"));
                    s.pages.vac_repair.repair_wait_status = true;
                    refresh_status(s);
                }
                Err(e) => {
                    s.pages.vac_repair.is_repairing = false;
                    s.pages.vac_repair.repair_wait_status = false;
                    let title = t("vacRepair.repairFailed");
                    s.toast("error", format!("{title}\n{e}"));
                }
            },
            _ => {}
        }
    }

    if s.pages.vac_repair.console_need_scroll {
        s.pages.vac_repair.console_need_scroll = false;
        tx.scroll_to_bottom_instant("vac-console-scroll");
        changed = true;
    }

    if s.pages.vac_repair.is_checking || s.pages.vac_repair.is_repairing {
        tx.wake_after(Duration::from_millis(50));
        changed = true;
    }
    changed
}

fn contrast_for(c: Color) -> Color {
    let lum = 0.299 * c.r + 0.587 * c.g + 0.114 * c.b;
    if lum > 0.5 { hex(0x1A1A1A) } else { Color::WHITE }
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum BtnKind {
    Accent,
    Outline,
    Ghost,
}

#[allow(clippy::too_many_arguments)]
fn vac_btn(
    label: String,
    ic: Option<El>,
    kind: BtnKind,
    size_sm: bool,
    loading: bool,
    disabled: bool,
    full_round: bool,
    custom_fg: Option<Color>,
    s: &AppState,
    spin: f32,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    let h = if size_sm { 32.0 } else { 40.0 };
    let px = if size_sm { 12.0 } else { 16.0 };
    let fs = if size_sm { 14.0 } else { 16.0 };
    let h = if kind == BtnKind::Ghost && full_round { 24.0 } else { h };
    let (px, fs) = if kind == BtnKind::Ghost && full_round { (8.0, 12.0) } else { (px, fs) };

    let off = loading || disabled;
    let (mut bg, mut hover_bg, fg, border_c) = match kind {
        BtnKind::Accent => (
            pal.accent,
            pal.accent.alpha(0.82),
            contrast_for(pal.accent),
            Color::TRANSPARENT,
        ),
        BtnKind::Outline => (
            if s.glass_on { pal.glass_btn_bg } else { if pal.dark { crate::theme::rgba(255, 255, 255, 0.12) } else { crate::theme::hex(0xEDF2F7) } },
            pal.hover,
            pal.text,
            if s.glass_on { pal.glass_btn_border } else { pal.input_border },
        ),
        BtnKind::Ghost => (
            Color::TRANSPARENT,
            pal.hover,
            custom_fg.unwrap_or(pal.text),
            Color::TRANSPARENT,
        ),
    };
    let fg = custom_fg.unwrap_or(fg);
    if !s.glass_on {
        bg = pal.solidify_btn_bg(bg);
        hover_bg = pal.solidify_btn_hover(bg, hover_bg);
    }

    let mut e = row()
        .h(h)
        .min_w(h)
        .px(px)
        .radius(if full_round { 999.0 } else { 24.0 })
        .items_center()
        .justify_center()
        .gap(8.0)
        .fill(bg)
        .hover(hover_bg)
        .motion(Spring::new(0.15, 0.0))
        .disabled(off)
        .opacity(if off { 0.45 } else { 1.0 });
    let glow_ring = s.glass_on && matches!(kind, BtnKind::Outline) && !full_round;
    if !full_round {
        e = e.continuous_corners();
        if !glow_ring {
            e = e.border(1.0, border_c);
        }
    }
    if !off {
        e = e.on_press(on_press);
    }
    if loading {
        e = e.child(ui::spinner(14.0, fg, spin));
    } else if let Some(ic) = ic {
        e = e.child(ic);
    }
    let mut e = e.child(text(label).font(ts(fs, 500.0)).color(fg));
    if glow_ring {
        e = e.child(crate::glass::glow_border_overlay(24.0, crate::glass::glow_ring_color(&pal), 1.5));
    }
    e
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum AlertTone {
    Info,
    Error,
}

fn alert_box(tone: AlertTone, msg: &str, s: &AppState) -> El {
    let pal_dark = s.dark;
    let (bg, fg, ic): (Color, Color, &'static rune::Icon) = if pal_dark {
        match tone {
            AlertTone::Error => (rgba(229, 62, 62, 0.20), hex(0xFEB2B2), &icons::AlertCircle),
            AlertTone::Info => (rgba(49, 130, 206, 0.20), hex(0x90CDF4), &icons::Info),
        }
    } else {
        match tone {
            AlertTone::Error => (hex(0xFED7D7), hex(0x9B2C2C), &icons::AlertCircle),
            AlertTone::Info => (hex(0xEBF8FF), hex(0x2C5282), &icons::Info),
        }
    };
    row()
        .w_full()
        .px(16.0)
        .py(12.0)
        .items_center()
        .gap(12.0)
        .radius(R_MD)
        .continuous_corners()
        .fill(bg)
        .child(icon(ic, 16.0).color(fg))
        .child(text(msg.to_string()).font(ts_lh(14.0, 400.0, 20.0)).color(fg).wrap().grow(1.0).min_w(0.0))
}

fn pill_badge(label: String, bg: Color, fg: Color) -> El {
    row()
        .px(10.0)
        .py(2.0)
        .radius(999.0)
        .fill(bg)
        .items_center()
        .child(text(label).font(ts(12.0, 600.0)).color(fg))
}

fn status_row(icon_el: El, label: &str, value: El, last: bool, s: &AppState) -> El {
    let pal = s.pal();
    let border_c = if pal.dark { rgba(255, 255, 255, 0.16) } else { hex(0xE2E8F0) };
    let label_c = if pal.dark { hex(0xE0E0E0) } else { hex(0x2D3748) };
    let mut outer = col().w_full().child(
        row()
            .w_full()
            .items_center()
            .justify_between()
            .gap(12.0)
            .py(10.0)
            .child(
                row()
                    .items_center()
                    .gap(10.0)
                    .min_w(0.0)
                    .child(icon_el)
                    .child(text(label.to_string()).font(ts(14.0, 400.0)).color(label_c).truncate()),
            )
            .child(value),
    );
    if !last {
        outer = outer.child(el().w_full().h(1.0).fill(border_c));
    }
    outer
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let pal = s.pal();
    let st = &s.pages.vac_repair;
    let spin = ((s.now * 2.0) % 1.0) as f32 * std::f32::consts::TAU;
    let (win_w, _) = cx.window_size();
    let label_c = if pal.dark { hex(0xE0E0E0) } else { hex(0x2D3748) };
    let sub_label_c = if pal.dark { hex(0x969696) } else { hex(0x718096) };
    let green = hex(0x38A169);
    let red = hex(0xE53E3E);
    let amber = hex(0xE5A50A);
    let amber_text = hex(0xB7791F);

    let refresh_btn = vac_btn(
        t("vacRepair.refresh"),
        Some(icon(&icons::RefreshCw, 14.0).color(pal.text)),
        BtnKind::Outline,
        true,
        st.is_checking,
        st.is_repairing,
        false,
        None,
        s,
        spin,
        |s: &mut AppState, _tx: &mut Tx| refresh_status(s),
    );

    let mut blocks: Vec<El> = Vec::new();

    if st.status.is_none() && st.is_checking {
        blocks.push(
            liquid_glass_card(
                row()
                    .w_full()
                    .padding(24.0)
                    .items_center()
                    .justify_center()
                    .gap(12.0)
                    .child(ui::spinner(16.0, pal.accent, spin))
                    .child(text(t("vacRepair.checking")).font(ts(14.0, 400.0)).color(sub_label_c)),
                s,
                GlassCardOpts::default(),
            )
            .w_full(),
        );
    }

    if let Some(status) = &st.status {
        if status.steam_installed && !status.steam_bin_exists {
            blocks.push(alert_box(AlertTone::Error, &t("vacRepair.serviceMissingHint"), s));
        }

        let running_pill = row()
            .px(8.0)
            .py(2.0)
            .radius(999.0)
            .fill(rgba(229, 165, 10, 0.12))
            .items_center()
            .gap(4.0)
            .help(t("vacRepair.steamRunningHint"))
            .child(icon(&icons::AlertTriangle, 12.0).color(amber_text))
            .child(text(t("vacRepair.running")).font(ts(12.0, 600.0)).color(amber_text));

        let mut info_head = row()
            .w_full()
            .items_center()
            .justify_between()
            .gap(8.0)
            .child(
                row()
                    .items_center()
                    .gap(8.0)
                    .child(icon(&icons::Gamepad2, 17.0).color(pal.accent))
                    .child(text(t("vacRepair.steamInfo")).font(ts(16.0, 700.0)).color(label_c)),
            );
        if status.steam_running {
            info_head = info_head.child(running_pill);
        }

        let r1_val: El = if let Some(p) = &status.steam_path {
            text(p.clone()).font(ts(12.0, 500.0)).color(label_c).truncate().max_w(260.0).help(p.clone())
        } else {
            pill_badge(t("vacRepair.notInstalled"), rgba(229, 62, 62, 0.14), red)
        };
        let r2_c = if status.steam_bin_exists { green } else { red };
        let r3_running_c = if status.steam_running { amber } else { green };

        let info_body = col()
            .w_full()
            .mt(8.0)
            .child(status_row(
                icon(&icons::FolderOpen, 15.0).color(label_c),
                &t("vacRepair.installPath"),
                r1_val,
                false,
                s,
            ))
            .child(status_row(
                icon(&icons::ShieldCheck, 15.0).color(r2_c),
                &t("vacRepair.steamService"),
                pill_badge(
                    if status.steam_bin_exists { t("vacRepair.serviceExists") } else { t("vacRepair.serviceMissing") },
                    if status.steam_bin_exists { rgba(56, 161, 105, 0.14) } else { rgba(229, 62, 62, 0.14) },
                    r2_c,
                ),
                false,
                s,
            ))
            .child(status_row(
                icon(&icons::Swords, 15.0).color(r3_running_c),
                &t("vacRepair.steamStatus"),
                pill_badge(
                    if status.steam_running { t("vacRepair.running") } else { t("vacRepair.notRunning") },
                    if status.steam_running { rgba(229, 165, 10, 0.12) } else { rgba(56, 161, 105, 0.14) },
                    if status.steam_running { amber_text } else { green },
                ),
                false,
                s,
            ));

        let card1 = liquid_glass_card(
            col().w_full().padding(20.0).child(info_head).child(info_body),
            s,
            GlassCardOpts::default(),
        )
        .w_full();

        let can_repair = status.steam_installed && status.steam_bin_exists;
        let repair_btn = vac_btn(
            if st.is_repairing { t("vacRepair.repairing") } else { t("vacRepair.startRepair") },
            Some(icon(&icons::Swords, 16.0).color(contrast_for(pal.accent))),
            BtnKind::Accent,
            false,
            st.is_repairing,
            !can_repair || st.is_checking,
            false,
            None,
            s,
            spin,
            |s: &mut AppState, _tx: &mut Tx| start_repair(s),
        )
        .grow(1.0)
        .w_full();

        let card2 = liquid_glass_card(
            col()
                .w_full()
                .padding(20.0)
                .child(
                    row()
                        .w_full()
                        .items_center()
                        .gap(8.0)
                        .mb(12.0)
                        .child(icon(&icons::Wrench, 17.0).color(pal.accent))
                        .child(text(t("vacRepair.operations")).font(ts(16.0, 700.0)).color(label_c)),
                )
                .child(row().w_full().gap(12.0).items_center().child(repair_btn))
                .child(col().w_full().mt(16.0).child(alert_box(AlertTone::Info, &t("vacRepair.firewallHint"), s))),
            s,
            GlassCardOpts::default(),
        )
        .w_full();

        let grid = if win_w >= 1280.0 {
            row()
                .w_full()
                .items_stretch()
                .gap(20.0)
                .child(row().grow(1.0).min_w(0.0).child(card1))
                .child(row().grow(1.0).min_w(0.0).child(card2))
        } else {
            col()
                .w_full()
                .gap(20.0)
                .child(card1)
                .child(card2)
        };
        blocks.push(grid);
    }

    // Console card (always rendered, like React).
    let clear_disabled = st.output.is_empty() || st.is_repairing;
    let console_head_right = vac_btn(
        t("vacRepair.clear"),
        Some(icon(&icons::Eraser, 12.0).color(sub_label_c)),
        BtnKind::Ghost,
        true,
        false,
        clear_disabled,
        true,
        Some(sub_label_c),
        s,
        spin,
        |s: &mut AppState, _tx: &mut Tx| {
            s.pages.vac_repair.output.clear();
        },
    );
    let mono_style = TextStyle::new(12.0, 400.0).family(Family::Named("Consolas")).lh(19.2);
    let mut lines = col().w_full().items_stretch();
    if st.output.is_empty() {
        lines = lines.child(
            text(t("vacRepair.consoleEmpty"))
                .font(mono_style)
                .color(rgba(255, 255, 255, 0.35))
                .wrap()
                .w_full(),
        );
    } else {
        for line in &st.output {
            lines = lines.child(
                text(line.clone())
                    .font(mono_style)
                    .color(hex(0xB9F6CA))
                    .wrap()
                    .w_full(),
            );
        }
    }

    let scroll_view = col()
        .key("vac-console-scroll")
        .w_full()
        .grow(1.0)
        .min_h(0.0)
        .scroll(ScrollSpec { stick_bottom: true })
        .child(lines);

    let mut con_title = row()
        .items_center()
        .gap(8.0)
        .child(icon(&icons::TerminalSquare, 17.0).color(pal.accent))
        .child(text(t("vacRepair.consoleTitle")).font(ts(16.0, 700.0)).color(label_c));
    if st.is_repairing {
        con_title = con_title.child(ui::spinner(12.0, pal.accent, spin));
    }

    let console_card = liquid_glass_card(
        col()
            .w_full()
            .padding(20.0)
            .child(
                row()
                    .w_full()
                    .items_center()
                    .justify_between()
                    .gap(8.0)
                    .mb(12.0)
                    .child(con_title)
                    .child(console_head_right),
            )
            .child(
                col()
                    .w_full()
                    .h(280.0)
                    .padding(12.0)
                    .radius(R_MD)
                    .continuous_corners()
                    .fill(rgba(10, 12, 16, 0.82))
                    .border(1.0, rgba(255, 255, 255, 0.08))
                    .child(scroll_view),
            ),
        s,
        GlassCardOpts::default(),
    )
    .w_full();
    blocks.push(console_card);

    let mut body = col().w_full().pt(32.0).child(page_header_mb(&t("vacRepair.title"), Some(refresh_btn), true, 20.0, s));
    let n = blocks.len();
    for (i, b) in blocks.into_iter().enumerate() {
        if i + 1 < n {
            body = body.child(col().w_full().pb(20.0).child(b));
        } else {
            body = body.child(b);
        }
    }

    col().w_full().child(body)
}
