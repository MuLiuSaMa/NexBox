//! 1:1 Rune port of `src/components/PawnioInstallModal.tsx`.
//! OWNER: Settings agent. Keep `pawnio_modal` signature unchanged.

use std::cell::RefCell;
use std::f32::consts::PI;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{LazyLock, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rune::{col, el, row, text, Color, El, LineCap, Path, Shape, StrokeStyle, Transition, Tx};

use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum InstallPhase {
    Confirm,
    Installing,
    Success,
    Failure,
}

struct PawnModalLocal {
    was_open: bool,
    phase: InstallPhase,
    error_msg: String,
}

impl Default for PawnModalLocal {
    fn default() -> Self {
        Self { was_open: false, phase: InstallPhase::Confirm, error_msg: String::new() }
    }
}

thread_local! {
    static MODAL_LOCAL: RefCell<PawnModalLocal> = RefCell::new(PawnModalLocal::default());
}

static INSTALLING_FLAG: AtomicBool = AtomicBool::new(false);
static WAKE_LOOP_RUNNING: AtomicBool = AtomicBool::new(false);
static INSTALL_RESULT: LazyLock<Mutex<Option<Result<String, String>>>> = LazyLock::new(|| Mutex::new(None));

pub fn pawnio_modal(
    is_open: bool,
    s: &AppState,
    on_close: impl Fn(&mut AppState, &mut Tx) + 'static,
    on_success: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    if !is_open {
        MODAL_LOCAL.with(|m| m.borrow_mut().was_open = false);
        return el().size(0.0, 0.0);
    }

    MODAL_LOCAL.with(|m| {
        let mut b = m.borrow_mut();
        if !b.was_open {
            b.was_open = true;
            b.phase = InstallPhase::Confirm;
            b.error_msg.clear();
        }
    });

    // Consume finished install result.
    if let Ok(mut slot) = INSTALL_RESULT.lock() {
        if let Some(res) = slot.take() {
            INSTALLING_FLAG.store(false, Ordering::SeqCst);
            MODAL_LOCAL.with(|m| {
                let mut b = m.borrow_mut();
                match res {
                    Ok(r) if r == "success" || r == "already_installed" => {
                        b.phase = InstallPhase::Success;
                        b.error_msg.clear();
                    }
                    Ok(other) => {
                        b.error_msg = other;
                        b.phase = InstallPhase::Failure;
                    }
                    Err(e) => {
                        b.error_msg = e;
                        b.phase = InstallPhase::Failure;
                    }
                }
            });
        }
    }

    let (phase, error_msg) = MODAL_LOCAL.with(|m| {
        let b = m.borrow();
        (b.phase, b.error_msg.clone())
    });

    if phase == InstallPhase::Installing {
        ensure_wake_loop();
    }

    let pal = s.pal();
    let on_close_rc = std::rc::Rc::new(on_close);
    let on_success_rc = std::rc::Rc::new(on_success);

    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.48))
        .inert();

    let dismiss_cb = on_close_rc.clone();
    let mut card = col()
        .w(448.0)
        .max_w_frac(0.92)
        .radius(12.0)
        .continuous_corners()
        .fill(if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) })
        .box_shadow(rune::Shadow { x: 0.0, y: 24.0, blur: 60.0, spread: 0.0, color: rgba(0, 0, 0, 0.35), inset: false })
        .transition(Transition::opacity())
        .modal_tx(phase == InstallPhase::Failure, move |s: &mut AppState, tx: &mut Tx| dismiss_cb(s, tx))
        .raise()
        .escape_band(rune::EscapeBand::MODAL);

    let title = match phase {
        InstallPhase::Confirm => "安装 PawnIO 驱动",
        InstallPhase::Installing => "正在安装 PawnIO 驱动",
        InstallPhase::Success => "安装完成",
        InstallPhase::Failure => "安装失败",
    };

    let close_cb = on_close_rc.clone();
    let header = row()
        .w_full()
        .px(24.0)
        .py(16.0)
        .items_center()
        .justify_between()
        .child(text(title.to_string()).font(ts(20.0, 600.0)).color(pal.text))
        .child(
            row()
                .size(32.0, 32.0)
                .radius(8.0).continuous_corners()
                .center()
                .fill(Color::TRANSPARENT)
                .hover(pal.hover)
                .on_press(move |s: &mut AppState, tx: &mut Tx| close_cb(s, tx))
                .child(rune::icon(&crate::icons::X, 16.0).color(pal.text_muted)),
        );

    card = card.child(header);

    match phase {
        InstallPhase::Confirm => {
            card = card.child(
                col()
                    .w_full()
                    .px(24.0)
                    .py(8.0)
                    .child(
                        text("将安装 PawnIO 内核驱动以获取 CPU 温度、风扇转速等更详细的传感器数据。")
                            .font(ts_lh(16.0, 400.0, 24.0))
                            .color(pal.text)
                            .wrap()
                            .mb(12.0),
                    )
                    .child(alert_box(&pal, false, "安装完成后将自动生效，无需重启系统。")),
            );
            let cancel_cb = on_close_rc.clone();
            card = card.child(footer_row(
                modal_btn("取消", BtnKind::Ghost, s, move |s: &mut AppState, tx: &mut Tx| cancel_cb(s, tx)),
                modal_btn("安装", BtnKind::Blue, s, move |s: &mut AppState, tx: &mut Tx| {
                    start_install();
                    let _ = tx;
                    let _ = s;
                }),
            ));
        }
        InstallPhase::Installing => {
            let angle = spin_angle();
            card = card.child(
                col()
                    .w_full()
                    .py(24.0)
                    .items_center()
                    .child(big_spinner(48.0, pal.accent, angle).mb(16.0))
                    .child(text("正在安装驱动，请稍候...").font(ts(16.0, 400.0)).color(pal.text))
            );
        }
        InstallPhase::Success => {
            card = card.child(
                col()
                    .w_full()
                    .px(24.0)
                    .py(8.0)
                    .child(
                        text("PawnIO 驱动已安装成功。")
                            .font(ts_lh(16.0, 400.0, 24.0))
                            .color(pal.text)
                            .wrap()
                            .mb(12.0),
                    )
            );
            card = card.child(single_ok_footer(modal_btn("好的", BtnKind::Blue, s, move |s: &mut AppState, tx: &mut Tx| {
                on_close_rc(s, tx);
                on_success_rc(s, tx);
            })));
        }
        InstallPhase::Failure => {
            card = card.child(
                col().w_full().px(24.0).py(8.0).child(
                    text(if error_msg.is_empty() { "安装失败".to_string() } else { error_msg })
                        .font(ts_lh(16.0, 400.0, 24.0))
                        .color(hex(0xF56565))
                        .wrap(),
                ),
            );
            let close_fail = on_close_rc.clone();
            card = card.child(single_ok_footer(modal_btn("关闭", BtnKind::DefaultGray, s, move |s: &mut AppState, tx: &mut Tx| {
                close_fail(s, tx);
            })));
        }
    }

    let layer = col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).w_full().h_full().center().child(card);

    crate::ui::portal_modal(
        col()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .w_full()
            .h_full()
            .child(scrim)
            .child(layer)
            .raise(),
    )
}

fn start_install() {
    if INSTALLING_FLAG.swap(true, Ordering::SeqCst) {
        return;
    }
    MODAL_LOCAL.with(|m| {
        let mut b = m.borrow_mut();
        b.phase = InstallPhase::Installing;
        b.error_msg.clear();
    });
    if let Ok(mut g) = INSTALL_RESULT.lock() {
        *g = None;
    }
    crate::api::wake_ui();
    ensure_wake_loop();

    nexbox_lib::host::enter_tokio_runtime();
    tokio::spawn(async move {
        let res = crate::api::call("install_pawnio_driver", serde_json::json!({})).await;
        let mapped = match res {
            Ok(v) => match v.as_str() {
                Some(s) => Ok(s.to_string()),
                None => Ok(v.to_string()),
            },
            Err(e) => Err(e),
        };
        INSTALLING_FLAG.store(false, Ordering::SeqCst);
        if let Ok(mut g) = INSTALL_RESULT.lock() {
            *g = Some(mapped);
        }
        crate::api::wake_ui();
    });
}

fn ensure_wake_loop() {
    if WAKE_LOOP_RUNNING.swap(true, Ordering::SeqCst) {
        return;
    }
    std::thread::spawn(|| {
        while INSTALLING_FLAG.load(Ordering::SeqCst) {
            std::thread::sleep(Duration::from_millis(50));
            crate::api::wake_ui();
        }
        WAKE_LOOP_RUNNING.store(false, Ordering::SeqCst);
    });
}

fn spin_angle() -> f32 {
    let ms = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_millis() as f64;
    ((ms % 900.0) / 900.0) as f32 * (2.0 * PI)
}

fn big_spinner(size: f32, color: Color, _angle: f32) -> El {
    let r = size * 0.5 - 4.0;
    let c = size * 0.5;
    let path = Path::arc([c, c], r, 0.0, PI * 1.45);
    let st = StrokeStyle::new().with_cap(LineCap::Round);
    let shape = Shape::new().stroke_path_styled(&path, 4.0, &st, color);
    el().size(size, size)
        .shape(shape)
        .looping(rune::LoopSpec::rotation(0.9).essential(true))
}

fn alert_box(pal: &crate::theme::Pal, warning: bool, msg: &str) -> El {
    // Chakra Alert subtle status colors.
    let (bg, icon_c) = if warning {
        (if pal.dark { rgba(237, 137, 54, 0.16) } else { hex(0xFFFAF0) }, if pal.dark { hex(0xF6AD55) } else { hex(0xDD6B20) })
    } else {
        (if pal.dark { rgba(66, 153, 225, 0.16) } else { hex(0xEBF8FF) }, if pal.dark { hex(0x63B3ED) } else { hex(0x3182CE) })
    };
    row()
        .w_full()
        .radius(12.0)
        .continuous_corners()
        .padding(12.0)
        .fill(bg)
        .gap(12.0)
        .items_center()
        .child(rune::icon(if warning { &crate::icons::AlertTriangle } else { &crate::icons::AlertCircle }, 18.0).color(icon_c).shrink())
        .child(text(msg.to_string()).font(ts_lh(14.0, 400.0, 20.0)).color(pal.text).wrap())
}

#[derive(Clone, Copy)]
enum BtnKind {
    Ghost,
    Blue,
    DefaultGray,
}

fn modal_btn(label: &str, kind: BtnKind, s: &AppState, on_press: impl Fn(&mut AppState, &mut Tx) + 'static) -> El {
    let pal = s.pal();
    let (mut bg, fg, mut hover_bg) = match kind {
        BtnKind::Ghost => (Color::TRANSPARENT, pal.text, pal.hover),
        BtnKind::Blue => (hex(0x3182CE), Color::WHITE, hex(0x2B6CB0)),
        BtnKind::DefaultGray => (
            if pal.dark { rgba(255, 255, 255, 0.16) } else { hex(0xEDF2F7) },
            if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) },
            if pal.dark { rgba(255, 255, 255, 0.24) } else { hex(0xE2E8F0) },
        ),
    };
    if !s.glass_on {
        if matches!(kind, BtnKind::DefaultGray) {
            bg = pal.solid_gray_bg();
            hover_bg = pal.solid_gray_hover();
        }
        bg = pal.solidify_btn_bg(bg);
        hover_bg = pal.solidify_btn_hover(bg, hover_bg);
    }
    row()
        .h(40.0)
        .px(16.0)
        .min_w(40.0)
        .radius(24.0)
        .continuous_corners()
        .fill(bg)
        .hover(hover_bg)
        .items_center()
        .justify_center()
        .on_press(on_press)
        .child(text(label.to_string()).font(ts(16.0, 500.0)).color(fg))
}

fn footer_row(cancel: El, confirm: El) -> El {
    row()
        .w_full()
        .pl(24.0)
        .pr(24.0)
        .pt(12.0)
        .pb(24.0)
        .justify_end()
        .items_center()
        .gap(12.0)
        .child(cancel)
        .child(confirm)
}

fn single_ok_footer(btn: El) -> El {
    row()
        .w_full()
        .pl(24.0)
        .pr(24.0)
        .pt(12.0)
        .pb(24.0)
        .justify_end()
        .items_center()
        .child(btn)
}
