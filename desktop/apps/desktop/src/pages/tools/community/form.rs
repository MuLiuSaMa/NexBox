//! 表单主体：1:1 `CommunityToolSubmitDialog` (`src/components/community-tools/community-tool-submit-dialog.tsx`)。

use rune::{col, icon, row, text, Color, El, TextEdit, Tx };

use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, ts};
use crate::ui::{self, SelectOption};

use super::{pick_icon, pick_zip, STANDARD_CATEGORIES};
use crate::pages::tools::tool_card::{solid_btn_ex, spinner_at};

fn edit_download_url(s: &mut AppState) -> &mut TextEdit { &mut s.pages.tools.community.form.download_url }
fn edit_download_filter(s: &mut AppState) -> &mut TextEdit { &mut s.pages.tools.community.form.download_filter }
fn edit_name(s: &mut AppState) -> &mut TextEdit { &mut s.pages.tools.community.form.name }
fn edit_description(s: &mut AppState) -> &mut TextEdit { &mut s.pages.tools.community.form.description }
fn edit_tags(s: &mut AppState) -> &mut TextEdit { &mut s.pages.tools.community.form.tags }
fn edit_publisher(s: &mut AppState) -> &mut TextEdit { &mut s.pages.tools.community.form.publisher }
fn edit_homepage(s: &mut AppState) -> &mut TextEdit { &mut s.pages.tools.community.form.homepage }
fn edit_version(s: &mut AppState) -> &mut TextEdit { &mut s.pages.tools.community.form.version }

fn form_label(label: &str, s: &AppState) -> El {
    let pal = s.pal();
    row()
        .w_full()
        .mb(8.0)
        .child(text(label.to_string()).font(ts(14.0, 500.0)).color(pal.text))
}

fn method_btn(
    label: &str,
    icon_static: &'static rune::Icon,
    active: bool,
    s: &AppState,
    on_press: impl Fn(&mut AppState, &mut Tx) + 'static,
) -> El {
    let pal = s.pal();
    if active {
        solid_btn_ex(
            label,
            Some(icon(icon_static, 16.0).color(pal.accent_fg)),
            pal.accent,
            pal.accent_fg,
            pal.accent_hover,
            None,
            32.0,
            12.0,
            14.0,
            true,
            s,
            false,
            on_press,
        )
    } else {
        solid_btn_ex(
            label,
            None,
            Color::TRANSPARENT,
            pal.accent,
            pal.hover,
            Some(pal.accent),
            32.0,
            12.0,
            14.0,
            true,
            s,
            false,
            on_press,
        )
    }
}

pub fn submit_form_body(s: &AppState, now: f64) -> El {
    let c = &s.pages.tools.community;
    let f = &c.form;
    let pal = s.pal();
    let desc_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };

    let mut root = col().w_full().gap(16.0);

    // Upload method switcher.
    let method_row = row()
        .w_full()
        .items_center()
        .gap(12.0)
        .child(method_btn(
            &t("tools.community.uploadZip"),
            &icons::Upload,
            f.method == "zip",
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.tools.community.form.method = "zip".to_string();
            },
        ))
        .child(method_btn(
            &t("tools.community.uploadLink"),
            &icons::Link2,
            f.method == "url",
            s,
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.tools.community.form.method = "url".to_string();
            },
        ));
    root = root.child(method_row);

    if f.method == "zip" {
        let zip_label = f
            .zip_path
            .as_deref()
            .map(super::display_file_name)
            .unwrap_or_else(|| t("tools.community.pickZip"));
        let pick_btn_icon: El = if f.picking {
            spinner_at(16.0, pal.text, now)
        } else {
            icon(&icons::Upload, 16.0).color(pal.text)
        };
        let pick_btn = solid_btn_ex(
            &zip_label,
            Some(pick_btn_icon),
            Color::TRANSPARENT,
            pal.text,
            pal.hover,
            Some(pal.border_strong),
            40.0,
            16.0,
            16.0,
            true,
            s,
            f.picking,
            |s: &mut AppState, _tx: &mut Tx| pick_zip(s),
        )
        .w_full();

        let mut fc = col().w_full().child(form_label(&t("tools.community.zipLabel"), s)).child(pick_btn);
        if !f.exes.is_empty() {
            let opts: Vec<SelectOption> = f.exes.iter().map(|e| SelectOption::new(e.clone(), e.clone())).collect();
            let sel = ui::custom_select(
                "comm-launch-select",
                &f.launch_target,
                &opts,
                0.0,
                s,
                |s: &mut AppState, v: String, _tx: &mut Tx| {
                    s.pages.tools.community.form.launch_target = v;
                },
            );
            fc = fc.child(col().w_full().mt(8.0).child(sel));
        }
        root = root.child(fc);
    } else {
        let url_block = col()
            .w_full()
            .gap(8.0)
            .child(ui::input("comm-dl-url", &f.download_url, "https://example.com/tool.zip", s, edit_download_url))
            .child(ui::input_sized(
                "comm-dl-filter",
                &f.download_filter,
                &t("tools.community.downloadFilter"),
                ui::InputSize::Sm,
                s,
                edit_download_filter,
            ))
            .child(text(t("tools.community.linkTip")).font(ts(12.0, 400.0)).color(desc_color).wrap());
        root = root.child(url_block);
    }

    // Name (required).
    root = root.child(
        col()
            .w_full()
            .child(form_label(&t("tools.community.name"), s))
            .child(ui::input("comm-name", &f.name, "", s, edit_name)),
    );

    // Category CustomSelect.
    let cat_opts: Vec<SelectOption> = STANDARD_CATEGORIES
        .iter()
        .map(|c| SelectOption::new(*c, *c))
        .collect();
    root = root.child(
        col()
            .w_full()
            .child(form_label(&t("tools.community.category"), s))
            .child(ui::custom_select(
                "comm-submit-cat",
                &f.category,
                &cat_opts,
                0.0,
                s,
                |s: &mut AppState, v: String, _tx: &mut Tx| {
                    s.pages.tools.community.form.category = v;
                },
            )),
    );

    // Description.
    root = root.child(
        col()
            .w_full()
            .child(form_label(&t("tools.community.description"), s))
            .child(ui::input(
                "comm-desc",
                &f.description,
                &t("tools.community.descriptionPlaceholder"),
                s,
                edit_description,
            )),
    );

    // Tags.
    root = root.child(
        col()
            .w_full()
            .child(form_label(&t("tools.community.tags"), s))
            .child(ui::input("comm-tags", &f.tags, &t("tools.community.tagsPlaceholder"), s, edit_tags)),
    );

    // Publisher + Version side by side.
    let publisher_col = col()
        .grow(1.0)
        .min_w(0.0)
        .child(form_label(&t("tools.community.publisher"), s))
        .child(ui::input("comm-publisher", &f.publisher, "", s, edit_publisher));
    let version_col = col()
        .grow(1.0)
        .min_w(0.0)
        .child(form_label(&t("tools.community.version"), s))
        .child(ui::input("comm-version", &f.version, "1.0", s, edit_version));
    root = root.child(row().w_full().gap(12.0).child(publisher_col).child(version_col));

    // Homepage.
    root = root.child(
        col()
            .w_full()
            .child(form_label(&t("tools.community.homepage"), s))
            .child(ui::input("comm-homepage", &f.homepage, "https://...", s, edit_homepage)),
    );

    // Icon picker.
    let icon_label = f
        .icon_path
        .as_deref()
        .map(super::display_file_name)
        .unwrap_or_else(|| t("tools.community.pickIcon"));
    root = root.child(
        col().w_full().child(form_label(&t("tools.community.icon"), s)).child(
            solid_btn_ex(
                &icon_label,
                Some(icon(&icons::Wrench, 16.0).color(pal.accent)),
                Color::TRANSPARENT,
                pal.accent,
                pal.hover,
                Some(pal.accent),
                40.0,
                16.0,
                16.0,
                true,
                s,
                false,
                |_s: &mut AppState, _tx: &mut Tx| pick_icon(),
            )
            .self_start(),
        ),
    );

    if c.submitting {
        let pulse = (((now * 2.4).sin() * 0.5 + 0.5) * 60.0 + 20.0) as f32;
        root = root.child(
            col()
                .w_full()
                .child(ui::progress_bar(pulse, 100.0, &pal, Some(pal.accent)))
                .child(
                    text(c.submit_progress.clone().unwrap_or_else(|| "...".to_string()))
                        .font(ts(12.0, 400.0))
                        .color(desc_color)
                        .mt(4.0),
                ),
        );
    }

    if let Some(msg) = &f.msg {
        root = root.child(text(msg.clone()).font(ts(12.0, 400.0)).color(hex(0xFC8181)).wrap());
    }

    root
}
