//! 未登录「登录获取数据源」QQ / 微信扫码登录视图（1:1 DataSourceLogin）。

use rune::{col, el, row, text, Color, Cx, El, LineCap, Shape, SurfaceFit, Transition, Tx};

use crate::images::ImgCache;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_BASE, R_LG};
use crate::ui;

use super::{ic, start_qr_gen, switch_qr_method, State};

fn qr_corners(accent: Color) -> El {
    el()
        .pin(Some(-6.0), Some(-6.0), Some(-6.0), Some(-6.0))
        .inert()
        .shape_with(move |sz: [f32; 2], _scale: f32| {
            let w = sz[0];
            let h = sz[1];
            let t = 2.5f32;
            let len = 20.0f32;
            let mut sh = Shape::new();
            sh = sh.line([0.0, t * 0.5], [len, t * 0.5], t, LineCap::Round, accent);
            sh = sh.line([t * 0.5, 0.0], [t * 0.5, len], t, LineCap::Round, accent);
            sh = sh.line([w - len, t * 0.5], [w, t * 0.5], t, LineCap::Round, accent);
            sh = sh.line([w - t * 0.5, 0.0], [w - t * 0.5, len], t, LineCap::Round, accent);
            sh = sh.line([0.0, h - t * 0.5], [len, h - t * 0.5], t, LineCap::Round, accent);
            sh = sh.line([t * 0.5, h - len], [t * 0.5, h], t, LineCap::Round, accent);
            sh = sh.line([w - len, h - t * 0.5], [w, h - t * 0.5], t, LineCap::Round, accent);
            sh.line([w - t * 0.5, h - len], [w - t * 0.5, h], t, LineCap::Round, accent)
        })
}

fn logo_box(is_qq: bool) -> El {
    let box_el = el()
        .size(38.0, 38.0)
        .radius(R_BASE)
        .continuous_corners()
        .clip_rounded(R_BASE)
        .center()
        .fill(if is_qq { Color::WHITE } else { Color::TRANSPARENT });
    if let Some(cache) = ImgCache::global() {
        let (key, raw): (&'static str, &[u8]) = if is_qq {
            ("df-qq-logo", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/df-qq.webp")))
        } else {
            ("df-wx-logo", include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../assets/df-wechat.webp")))
        };
        if let Some(px) = cache.bytes(key, &raw[..], 76.0) {
            let sz = if is_qq { 28.0 } else { 38.0 };
            return box_el.child(el().size(sz, sz).pixels_fit(&px, SurfaceFit::Fit));
        }
    }
    box_el.child(ic("QrCode", 22.0, hex(0x333333)))
}

fn platform_btn(method_id: &'static str, name: &str, desc: &str, active: bool, s: &AppState) -> El {
    let pal = s.pal();
    let mut bg = if active { pal.accent.alpha(0.086) } else { Color::TRANSPARENT };
    let mut hover_bg = if active { pal.accent.alpha(0.14) } else { pal.hover };
    if !s.glass_on {
        bg = pal.solidify_btn_bg(bg);
        hover_bg = pal.solidify_btn_hover(bg, hover_bg);
    }
    let mut r = row()
        .w_full()
        .h(66.0)
        .px(14.0)
        .radius(R_LG)
        .continuous_corners()
        .fill(bg)
        .border(1.0, if active { pal.accent.alpha(0.33) } else { pal.border })
        .hover(hover_bg)
        .items_center()
        .gap(12.0)
        .child(logo_box(method_id == "qq"))
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .items_start()
                .gap(2.0)
                .child(text(name.to_string()).font(ts(14.0, 700.0)).color(if active { pal.accent } else { pal.text }))
                .child(text(desc.to_string()).font(ts(12.0, 400.0)).color(pal.text_secondary)),
        );
    if active {
        r = r.child(ic("CheckCircle2", 16.0, pal.accent));
    }
    r.on_press(move |s: &mut AppState, _tx: &mut Tx| {
        switch_qr_method(&mut s.pages.delta_stats, method_id);
    })
}

fn qr_box_view(st: &State, s: &AppState) -> El {
    let pal = s.pal();
    let expired = st.qr_phase == "expired";
    let success = st.qr_phase == "success";
    let qr_inner: El = if !st.qr_b64.is_empty() {
        let src = format!("data:{};base64,{}", st.qr_img_type, st.qr_b64);
        let e = el().size(236.0, 236.0).transition(Transition::opacity());
        let e = if let Some(px) = ImgCache::global().and_then(|c| c.resolve(&src, 236.0)) {
            e.pixels_fit(&px, SurfaceFit::Fit)
        } else {
            e
        };
        e.opacity(if expired { 0.18 } else { 1.0 })
    } else {
        let mut box_el = col()
            .size(236.0, 236.0)
            .center()
            .gap(8.0)
            .child(if st.qr_generating {
                ui::spinner(28.0, pal.accent, st.spin_angle)
            } else {
                ic("AlertCircle", 22.0, hex(0xED8936))
            });
        if !st.qr_generating {
            box_el = box_el
                .child(text("生成失败，点击重试").font(ts(12.0, 600.0)).color(hex(0x666666)))
                .on_press(|s: &mut AppState, _tx: &mut Tx| {
                    let m = s.pages.delta_stats.qr_method.clone();
                    start_qr_gen(&mut s.pages.delta_stats, &m);
                });
        }
        box_el
    };

    let mut wrap = el()
        .size(260.0, 260.0)
        .radius(R_LG)
        .continuous_corners()
        .fill(Color::WHITE)
        .border(1.0, if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) })
        .center()
        .child(qr_corners(pal.accent))
        .child(qr_inner);

    if expired {
        wrap = wrap.child(
            el()
                .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
                .radius(R_LG)
                .continuous_corners()
                .fill(rgba(255, 255, 255, 0.85))
                .hover(rgba(255, 255, 255, 0.95))
                .center()
                .on_press(|s: &mut AppState, _tx: &mut Tx| {
                    let m = s.pages.delta_stats.qr_method.clone();
                    start_qr_gen(&mut s.pages.delta_stats, &m);
                })
                .child(
                    col()
                        .items_center()
                        .gap(6.0)
                        .inert()
                        .child(ic("RefreshCw", 26.0, pal.accent))
                        .child(text("二维码已失效，点击刷新").font(ts(12.0, 700.0)).color(hex(0x4A5568))),
                ),
        );
    }
    if success {
        wrap = wrap.child(
            el()
                .pin(None, Some(-8.0), Some(-8.0), None)
                .size(28.0, 28.0)
                .radius(14.0).continuous_corners()
                .fill(hex(0x48BB78))
                .center()
                .child(ic("CheckCircle2", 16.0, Color::WHITE)),
        );
    }
    wrap
}

pub(crate) fn login_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.delta_stats;
    let (_, win_h) = cx.window_size();

    let accent_box = row()
        .radius(R_LG)
        .continuous_corners()
        .padding(14.0)
        .fill(pal.accent.alpha(0.1))
        .border(1.0, pal.accent.alpha(0.27))
        .center()
        .child(ic("QrCode", 30.0, pal.accent));

    let left_head = col()
        .w_full()
        .items_start()
        .gap(16.0)
        .child(accent_box)
        .child(
            col()
                .w_full()
                .items_start()
                .gap(6.0)
                .child(text("登录获取数据源").font(ts(18.0, 600.0)).color(pal.text))
                .child(
                    text("扫码登录 WeGame 账号，自动同步战绩与藏品数据，登录凭证仅保存在本机。")
                        .font(ts(14.0, 400.0))
                        .color(pal.text_secondary)
                        .wrap(),
                ),
        );

    let left_col = col()
        .w(280.0)
        .min_w(0.0)
        .justify_center()
        .items_start()
        .gap(28.0)
        .child(left_head)
        .child(
            col()
                .w_full()
                .gap(12.0)
                .child(platform_btn("qq", "QQ 登录", "使用 QQ 扫一扫授权", st.qr_method == "qq", s))
                .child(platform_btn("wx", "微信登录", "使用微信扫一扫授权", st.qr_method == "wx", s)),
        );

    let divider = el().w(1.0).h_full().fill(pal.border).inert();

    let (status_text, status_ok) = match st.qr_phase.as_str() {
        "waiting" => (if st.qr_method == "qq" { "请打开 QQ 扫一扫" } else { "请打开微信扫一扫" }, false),
        "scanned" => ("已扫码，请在手机上确认", true),
        "success" => ("登录成功，正在加载数据…", true),
        _ => ("二维码已失效", false),
    };
    let status_color = if status_ok {
        hex(0x48BB78)
    } else if st.qr_phase == "expired" {
        hex(0xED8936)
    } else {
        pal.text_secondary
    };

    let mut status_icons = row().items_center().gap(6.0);
    match st.qr_phase.as_str() {
        "scanned" => {
            status_icons = status_icons.child(ic("CheckCircle2", 15.0, hex(0x48BB78)));
        }
        "success" => {
            status_icons = status_icons
                .child(ic("CheckCircle2", 15.0, hex(0x48BB78)))
                .child(ui::spinner(14.0, pal.accent, st.spin_angle));
        }
        "waiting" => {
            status_icons = status_icons.child(ui::spinner(14.0, pal.accent, st.spin_angle));
        }
        _ => {
            status_icons = status_icons.child(ic("AlertCircle", 15.0, hex(0xED8936)));
        }
    }
    status_icons = status_icons.child(text(status_text).font(ts(14.0, 600.0)).color(status_color));

    let mut right_col = col()
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .justify_center()
        .gap(16.0)
        .child(qr_box_view(st, s))
        .child(row().min_h(20.0).items_center().child(status_icons));

    if !st.qr_error.is_empty() {
        right_col = right_col.child(
            col()
                .max_w(360.0)
                .child(text(st.qr_error.clone()).font(ts(14.0, 400.0)).color(pal.red).wrap()),
        );
    }

    let content = row()
        .w_full()
        .items_stretch()
        .gap(40.0)
        .child(left_col)
        .child(divider)
        .child(right_col);

    let card = super::glass(col().w_full().padding(32.0).child(content), s).w_full().max_w(980.0);

    col()
        .w_full()
        .py(32.0)
        .min_h((win_h * 0.62).max(380.0))
        .justify_center()
        .child(el().w_full().center().child(card))
}
