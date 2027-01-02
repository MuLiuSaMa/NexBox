//! 1:1 Rune port of `src/pages/OtherGunCodePlatformsPage.tsx`.

use rune::{col, icon, text, Cx, El, Tx};
use serde_json::json;

use crate::icons;
use crate::state::AppState;
use crate::theme::{ts, ts_lh, R_3XL};
use crate::widgets::page_header_mb;

use crate::pages::delta_force::controls::{outline_fg, tr, BtnSz, DButton};
use crate::pages::delta_force::surface::df_shell;

#[derive(Default)]
pub struct State {
    pub inited: bool,
}

const TAG_OPEN_PLATFORM: &str = "other-platforms.open-window";

fn unix_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let text_color = if pal.dark { rune::Color::WHITE } else { rune::Color::BLACK };
    let primary = pal.accent;

    let platforms: [(&str, &str, &str, &str, &str, &str); 4] = [
        ("maqt", "deltaForce.otherPlatforms.maqt.name", "码枪堂", "https://maqt.top/home", "deltaForce.otherPlatforms.maqt.description", "码枪堂改枪码平台"),
        ("anxu", "deltaForce.otherPlatforms.anxu.name", "ANXU改枪码", "https://guns.anxu.cc/", "deltaForce.otherPlatforms.anxu.description", "ANXU改枪码平台"),
        ("aitags", "deltaForce.otherPlatforms.aitags.name", "主播改枪码", "https://g.aitags.cn/live", "deltaForce.otherPlatforms.aitags.description", "主播改枪码平台"),
        ("xiaotao", "deltaForce.otherPlatforms.xiaotao.name", "小涛查", "https://orzice.com/v/gun_gqm", "deltaForce.otherPlatforms.xiaotao.description", "小涛查改枪码平台"),
    ];

    let header = page_header_mb(&tr("deltaForce.otherPlatforms.title", "其他改枪码平台"), None, true, 24.0, s);

    let desc = text(tr("deltaForce.otherPlatforms.description", "以下是一些其他改枪码平台，点击可在浏览器中打开"))
        .font(ts(14.0, 400.0))
        .color(text_color)
        .wrap()
        .mb(24.0);

    let win_w = cx.window_size().0;
    let cols = if win_w >= 1680.0 { 4 } else if win_w >= 768.0 { 2 } else { 1 };
    let mut grid = col().w_full().equal_columns(cols).gap(16.0);

    for (id, n_key, n_def, url, d_key, d_def) in platforms {
        let name = tr(n_key, n_def);
        let name_for_title = name.clone();
        let description = tr(d_key, d_def);
        let url_str = url.to_string();

        let icon_fg = outline_fg(s);
        let open_btn = DButton::outline_accent(tr("deltaForce.openPlatform", "打开平台"))
            .size(BtnSz::Sm)
            .hover_alpha(0x15 as f32 / 255.0)
            .icon_left(icon(&icons::ExternalLink, 14.0).color(icon_fg))
            .build(s, move |_s: &mut AppState, _: &mut Tx| {
                crate::api::spawn_call(
                    TAG_OPEN_PLATFORM,
                    "open_platform_window",
                    json!({
                        "url": url_str.clone(),
                        "title": name_for_title.clone(),
                        "label": format!("{}-{}", id, unix_ms()),
                    }),
                );
            })
            .self_start();

        let content = col()
            .w_full()
            .items_stretch()
            .gap(12.0)
            .child(text(name).font(ts_lh(16.0, 700.0, 19.2)).color(text_color).wrap())
            .child(text(description).font(ts(14.0, 400.0)).color(text_color).wrap())
            .child(text(url).font(ts(12.0, 400.0)).color(primary).wrap_anywhere().w_full())
            .child(open_btn);

        grid = grid.child(df_shell(content, 20.0, R_3XL, None, s));
    }

    col()
        .w_full()
        .pt(32.0)
        .pb(32.0)
        .on_mount(|s: &mut AppState, _: &mut Tx| {
            s.pages.other_gun_code_platforms.inited = true;
        })
        .child(header)
        .child(desc)
        .child(grid)
}

pub fn poll(s: &mut AppState, _now: f64, _tx: &mut Tx) -> bool {
    let mut changed = false;
    if s.take_query(TAG_OPEN_PLATFORM).is_some() {
        // React logs console error only; no toast on failure.
        changed = true;
    }
    changed
}
