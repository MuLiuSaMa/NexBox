//! 我的藏品 Tab + 放大预览弹窗（1:1 Collections）。

use std::collections::HashMap;

use rune::{col, el, row, text, Color, Cx, El, SurfaceFit, Transition, Tx};
use serde_json::Value;

use crate::images::ImgCache;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, R_3XL, R_BASE, R_MD};
use crate::widgets::GlassCardOpts;
use crate::ui;

use super::{
    dict_key, first_non_null, ic, js_num, js_str, pick_num, refresh_collect_bg, str_f, PreviewData, SkinEntry,
};

const CATS: [(&str, &str); 6] = [
    ("all", "全部"),
    ("weapon", "武器"),
    ("operator", "干员"),
    ("vehicle", "载具"),
    ("pendant", "挂饰"),
    ("collection", "典藏"),
];

struct GradeColor {
    border: Color,
    c0: Option<Color>,
    c1: Option<Color>,
    flat_bg: Color,
    is_dark_mode: bool,
    sub_text: Color,
}

fn item_grade(it: &Value, skin: Option<&SkinEntry>) -> f64 {
    match skin.and_then(|s| s.grade) {
        Some(g) => g,
        None => pick_num(it, &["grade", "quality"]),
    }
}

fn grade_color(it: &Value, skin: Option<&SkinEntry>, is_dark: bool, sub_color: Color) -> GradeColor {
    let grade = item_grade(it, skin);
    let alpha2 = if is_dark { 0.5 } else { 0.45 };
    let (r, g, b) = if grade >= 6.0 {
        (229, 62, 62)
    } else if grade >= 5.0 {
        (221, 107, 32)
    } else if grade >= 4.0 {
        (128, 90, 213)
    } else if grade >= 3.0 {
        (66, 153, 225)
    } else if grade >= 2.0 {
        (72, 187, 120)
    } else {
        return GradeColor {
            border: if is_dark { hex(0x444444) } else { hex(0xCBD5E0) },
            c0: None,
            c1: None,
            flat_bg: if is_dark { rgba(255, 255, 255, 0.05) } else { rgba(255, 255, 255, 0.4) },
            is_dark_mode: false,
            sub_text: sub_color,
        };
    };
    let (br, bg_, bb) = match (r, g, b) {
        (229, 62, 62) => (127, 29, 29),
        (221, 107, 32) => (124, 45, 18),
        (128, 90, 213) => (66, 32, 128),
        (66, 153, 225) => (23, 64, 120),
        _ => (20, 100, 60),
    };
    GradeColor {
        border: rgba(r, g, b, 0.7),
        c0: Some(rgba(r, g, b, 0.55)),
        c1: Some(rgba(br, bg_, bb, alpha2)),
        flat_bg: Color::TRANSPARENT,
        is_dark_mode: true,
        sub_text: Color::WHITE,
    }
}

fn skin_key(it: &Value) -> String {
    let id = first_non_null(&[it.get("id"), it.get("gid")]).cloned().unwrap_or(Value::Null);
    dict_key(&id)
}

fn categorize(it: &Value, skins: &HashMap<String, SkinEntry>) -> &'static str {
    let skin = skins.get(&skin_key(it));
    let grade = item_grade(it, skin);
    let second = skin
        .and_then(|s| s.second_class.clone())
        .unwrap_or_else(|| {
            first_non_null(&[it.get("secondClass"), it.get("type")]).map(js_str).unwrap_or_default()
        });
    if grade >= 6.0 && (second == "gun" || second == "dagger") {
        return "collection";
    }
    if second == "gun" || second == "dagger" {
        return "weapon";
    }
    if second == "vehicle" {
        return "vehicle";
    }
    if second == "operator" {
        return "operator";
    }
    if second == "pendant" {
        return "pendant";
    }
    let raw_second = str_f(it, "secondClass");
    match raw_second.as_str() {
        "gun" | "dagger" => "weapon",
        "vehicle" => "vehicle",
        "operator" => "operator",
        "pendant" => "pendant",
        _ => "other",
    }
}

fn item_name(it: &Value) -> String {
    first_non_null(&[it.get("name"), it.get("gun_name"), it.get("item_name"), it.get("objName")])
        .map(js_str)
        .unwrap_or_else(|| "藏品".to_string())
}

fn item_num(it: &Value) -> i64 {
    let raw = match it.get("num").filter(|v| !v.is_null()) {
        Some(v) => js_num(v),
        None => 1.0,
    };
    if raw == 0.0 { 1 } else { raw as i64 }
}

fn merge_items<'a>(items: impl Iterator<Item = &'a Value>, skins: &HashMap<String, SkinEntry>) -> Vec<(&'a Value, i64, &'static str)> {
    let mut out: Vec<(&Value, i64, &'static str)> = Vec::new();
    let mut idx_map: HashMap<String, usize> = HashMap::new();
    for it in items {
        let cat = categorize(it, skins);
        let name = item_name(it);
        let key = format!("{}|{}", cat, name);
        if let Some(&pos) = idx_map.get(&key) {
            out[pos].1 += item_num(it);
        } else {
            idx_map.insert(key, out.len());
            out.push((it, item_num(it), cat));
        }
    }
    out
}

fn img_of(it: &Value) -> String {
    const KEYS: [&str; 14] = [
        "icon", "img", "image", "img_url", "icon_url", "pic_url", "url", "pic",
        "skin_img", "skin_image", "skinImg", "item_img", "goods_img", "avatar",
    ];
    for k in KEYS {
        if let Some(v) = it.get(k).and_then(|x| x.as_str()) {
            let len_ok = v.len() > 4 && v.len() < 400;
            let chars_ok = v.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'/' || b == b':' || b == b'.' || b == b'-');
            if len_ok && chars_ok && (v.contains('/') || v.contains('.')) {
                if v.starts_with("http") || v.starts_with("//") {
                    return v.to_string();
                }
                return format!("https://{}", v);
            }
        }
    }
    let id_v = first_non_null(&[it.get("id"), it.get("gid")]);
    let id = id_v.map(js_str).unwrap_or_default();
    if id.len() >= 5 && id.bytes().all(|b| b.is_ascii_digit()) {
        return format!("https://playerhub.df.qq.com/playerhub/60004/object/{}.png", id);
    }
    String::new()
}

fn normalized_url(img: &str) -> String {
    if img.starts_with("//") {
        format!("https:{}", img)
    } else {
        img.to_string()
    }
}

fn close_preview(s: &mut AppState, _tx: &mut Tx) {
    s.pages.delta_stats.c_preview = None;
}

pub(crate) fn collection_view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let _ = cx;
    let pal = s.pal();
    let st = &s.pages.delta_stats;
    let skins = &st.skins;

    let all_merged = merge_items(st.c_items.iter(), skins);
    let filtered_items: Vec<&Value> = st
        .c_items
        .iter()
        .filter(|it| st.c_active_cat == "all" || categorize(it, skins) == st.c_active_cat)
        .collect();
    let merged = merge_items(filtered_items.into_iter(), skins);

    let top = row()
        .w_full()
        .items_center()
        .justify_between()
        .child(text(format!("我的藏品（{} 种）", merged.len())).font(ts(14.0, 400.0)).color(pal.text_secondary))
        .child(
            {
                let mut rb = el()
                    .size(28.0, 28.0)
                    .radius(14.0)
                    .center();
                if !s.glass_on {
                    rb = rb.fill(pal.solid_btn_bg());
                }
                rb.hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
                    .on_press(|_s: &mut AppState, _tx: &mut Tx| {
                        refresh_collect_bg();
                    })
                    .help("刷新藏品")
                    .child(ic("RefreshCw", 14.0, pal.text))
            },
        );

    let mut cat_row = row().w_full().gap(8.0).pb(4.0).scroll_x();
    for (key, label) in CATS {
        let count = if key == "all" {
            all_merged.len()
        } else {
            all_merged.iter().filter(|(_, _, c)| *c == key).count()
        };
        let active = st.c_active_cat == key;
        let mut btn = row()
            .shrink()
            .px(12.0)
            .py(6.0)
            .radius(R_BASE)
            .continuous_corners()
            .items_center()
            .center()
            .fill(if active { pal.accent } else if !s.glass_on { pal.solid_btn_bg() } else { Color::TRANSPARENT })
            .child(
                text(format!("{} ({})", label, count))
                    .font(ts(12.0, 500.0))
                    .color(if active { Color::WHITE } else { pal.text_secondary }),
            )
            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.delta_stats.c_active_cat = key.to_string();
            });
        if !active {
            btn = btn.hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() });
        }
        cat_row = cat_row.child(btn);
    }

    let out = col().w_full().min_w(0.0).gap(16.0).child(top).child(cat_row);

    if st.c_loading {
        return out.child(row().w_full().py(32.0).justify_center().child(ui::spinner(20.0, pal.accent, st.spin_angle)));
    }
    if merged.is_empty() {
        let msg = if st.c_active_cat == "all" { "暂无藏品数据，请先登录数据源" } else { "该分类下暂无藏品" };
        return out.child(
            col()
                .w_full()
                .py(32.0)
                .center()
                .child(text(msg).font(ts(14.0, 400.0)).color(pal.text_secondary)),
        );
    }

    let mut cards: Vec<El> = Vec::with_capacity(merged.len());
    for (it, total, cat) in &merged {
        let skin = skins.get(&skin_key(it));
        let gc = grade_color(it, skin, pal.dark, pal.text_secondary);
        let cat_label = CATS
            .iter()
            .find(|(k, _)| k == cat)
            .map(|(_, l)| *l)
            .unwrap_or(if *cat == "other" { "其他" } else { "" })
            .to_string();
        let name = item_name(it);
        let img = img_of(it);

        let px_opt = if !img.is_empty() {
            ImgCache::global().and_then(|c| c.resolve(&normalized_url(&img), 120.0))
        } else {
            None
        };
        let inner_img: El = if let Some(px) = &px_opt {
            el().w_full().h(72.0).pixels_fit(px, SurfaceFit::Fit)
        } else {
            ic("Package", 22.0, if gc.is_dark_mode { rgba(255, 255, 255, 0.8) } else { pal.text_secondary })
        };
        let mut img_area = el()
            .w_full()
            .h(72.0)
            .radius(R_MD)
            .continuous_corners()
            .clip_rounded(R_MD)
            .fill(rgba(0, 0, 0, 0.18))
            .center()
            .child(inner_img);
        if *total > 1 {
            img_area = img_area.child(
                row()
                    .pin(None, Some(4.0), Some(4.0), None)
                    .px(6.0)
                    .py(1.0)
                    .radius(999.0)
                    .fill(rgba(0, 0, 0, 0.55))
                    .child(text(format!("×{}", total)).font(ts(11.0, 600.0)).color(Color::WHITE)),
            );
        }

        let content = col()
            .w_full()
            .padding(12.0)
            .gap(6.0)
            .child(img_area)
            .child(
                text(name.clone())
                    .font(ts(14.0, 700.0))
                    .color(if gc.is_dark_mode { Color::WHITE } else { pal.text })
                    .max_lines(1),
            )
            .child(text(cat_label.clone()).font(ts(12.0, 600.0)).color(if gc.is_dark_mode { rgba(255, 255, 255, 0.9) } else { gc.sub_text }).max_lines(1));

        let mut card = crate::widgets::liquid_glass_card(content, s, GlassCardOpts::default());
        if let (Some(c0), Some(c1)) = (gc.c0, gc.c1) {
            if s.glass_on {
                card = card.linear_gradient(3.0 * std::f32::consts::PI / 4.0, &[(0.0, c0), (1.0, c1)]);
            } else {
                card = card.linear_gradient(
                    3.0 * std::f32::consts::PI / 4.0,
                    &[(0.0, pal.solidify_btn_bg(c0)), (1.0, pal.solidify_btn_bg(c1))],
                );
            }
        } else {
            card = card.fill(if s.glass_on { gc.flat_bg } else { pal.solid_gray_bg() });
        }
        let total_v = *total;
        let preview = PreviewData { name, cat_label, total: total_v, img };
        card = card
            .border(if s.glass_on { 0.0 } else { 1.0 }, gc.border)
            .hover(if gc.is_dark_mode { Color::WHITE.alpha(0.04) } else { pal.hover })
            .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                s.pages.delta_stats.c_preview = Some(preview.clone());
            });
        cards.push(card);
    }

    out.child(super::grid_n(4, 12.0, cards))
}

pub(crate) fn preview_modal(s: &AppState, _cx: &mut Cx<AppState>, _win_insets: [f32; 4]) -> Option<El> {
    let p = s.pages.delta_stats.c_preview.as_ref()?;
    let pal = s.pal();

    let header = row()
        .w_full()
        .px(16.0)
        .py(16.0)
        .justify_between()
        .items_center()
        .gap(12.0)
        .child(
            col()
                .grow(1.0)
                .min_w(0.0)
                .items_start()
                .gap(2.0)
                .child(text(p.name.clone()).font(ts(18.0, 700.0)).color(pal.text).max_lines(1))
                .child(
                    text(format!("{}{}", p.cat_label, if p.total > 1 { format!(" · ×{}", p.total) } else { String::new() }))
                        .font(ts(12.0, 600.0))
                        .color(pal.text_secondary),
                ),
        )
        .child(
            row()
                .size(32.0, 32.0)
                .radius(16.0)
                .center()
                .hover(pal.hover)
                .on_press(close_preview)
                .child(ic("X", 20.0, pal.text)),
        );

    let url = normalized_url(&p.img);
    let img_el: El = if !p.img.is_empty() {
        if let Some(px) = ImgCache::global().and_then(|c| c.resolve(&url, 440.0)) {
            el().w_full().h(320.0).pixels_fit(&px, SurfaceFit::Fit)
        } else {
            col().w_full().h(320.0).center().child(ic("Package", 80.0, pal.text_secondary))
        }
    } else {
        col().w_full().h(320.0).center().child(ic("Package", 80.0, pal.text_secondary))
    };

    let body = col().w_full().padding(24.0).min_h(260.0).center().child(img_el);

    let card = col()
        .w(520.0)
        .max_w_frac(0.9)
        .radius(R_3XL)
        .continuous_corners()
        .fill(pal.solid_modal_bg())
        .border(1.0, if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) })
        .transition(Transition::opacity())
        .modal_tx(true, close_preview)
        .escape_band(rune::EscapeBand::MODAL)
        .child(header)
        .child(el().w_full().h(1.0).fill(if pal.dark { rgba(255, 255, 255, 0.1) } else { rgba(160, 170, 190, 0.4) }))
        .child(body);

    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.65))
        .transition(Transition::opacity())
        .inert();

    let layer = col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).center().child(card);

    Some(crate::ui::portal_modal(
        col()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .raise()
            .child(scrim)
            .child(layer),
    ))
}
