//! 1:1 port of `SponsorSettings` (`SponsorNameCard` + `SponsorListPanel`) from `src/pages/SettingsPage.tsx`.

use rune::{col, row, text, Align, Cx, El, Tx, el };

use crate::state::AppState;
use crate::theme::{hex, rgba, ts};
use crate::widgets::{liquid_glass_card, GlassCardOpts};

use super::common as c;

const SPONSOR_CHUNK_SIZE: usize = 24;

pub struct SponsorState {
    pub inited: bool,
    pub loading: bool,
    pub error: bool,
    pub all_items: Vec<(String, String)>,
    pub shown: usize,
    pub next_chunk_at_ms: i64,
}

impl Default for SponsorState {
    fn default() -> Self {
        Self {
            inited: false,
            loading: true,
            error: false,
            all_items: Vec::new(),
            shown: 0,
            next_chunk_at_ms: 0,
        }
    }
}

pub(crate) fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.settings.sponsor;
    let title_c = c::title_color(&pal);
    let label_c = c::label_color(&pal);
    let sub_c = c::sub_label_color(&pal);
    let card_b = c::card_border(&pal);

    let mut root = col().w_full().min_w(0.0);
    root = root.child(crate::widgets::adaptive_page_title(
        text(c::t("settings.sponsorSettings.title")).font(ts(18.0, 700.0)),
        s,
        title_c,
    ).mb(8.0));
    root = root.child(text(c::t("settings.sponsorSettings.description")).font(ts(14.0, 400.0)).color(sub_c).mb(24.0).wrap());

    let qr_card = |key: &str, bytes: &[u8], label_key: &str, s: &AppState| -> El {
        let img = el()
            .size(180.0, 180.0)
            .radius(48.0).continuous_corners()
            .clip_rounded(48.0)
            .border(1.0, card_b)
            .border_layout()
            .center()
            .fill(c::input_bg(&pal))
            .child(c::embedded_img(key, bytes, 180.0, 178.0, 178.0, rune::SurfaceFit::Fit));
        let body = col().w(240.0).max_w(240.0).padding(24.0).items_center().gap(16.0)
            .child(img)
            .child(text(c::t(label_key)).font(ts(14.0, 500.0)).color(label_c).align(Align::Center));
        liquid_glass_card(body, s, GlassCardOpts::default())
    };

    root = root.child(
        row().w_full().items_stretch().justify_center().gap(24.0)
            .child(qr_card(
                "sponsor:wechat",
                include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/sponsor/wechat.webp")),
                "settings.sponsorSettings.wechat",
                s,
            ))
            .child(qr_card(
                "sponsor:alipay",
                include_bytes!(concat!(env!("CARGO_MANIFEST_DIR"), "/../../../public/sponsor/alipay.webp")),
                "settings.sponsorSettings.alipay",
                s,
            )),
    );

    root = root.child(
        row().w_full().justify_center().mt(24.0).child(
            text(c::t("settings.sponsorSettings.thankYou")).font(ts(14.0, 400.0)).color(sub_c).align(Align::Center),
        ),
    );

    let mut list_block = col().w_full().mt(32.0)
        .child(text(c::t("settings.sponsorSettings.sponsorList.title")).font(ts(18.0, 700.0)).color(title_c).mb(16.0).wrap());

    if st.loading {
        list_block = list_block.child(c::padding_center_msg(&c::t("settings.sponsorSettings.sponsorList.loading"), sub_c));
    } else if st.error {
        list_block = list_block.child(c::padding_center_msg(&c::t("settings.sponsorSettings.sponsorList.error"), sub_c));
    } else if st.all_items.is_empty() {
        list_block = list_block.child(c::padding_center_msg(&c::t("settings.sponsorSettings.sponsorList.empty"), sub_c));
    } else {
        let glass = s.glass_on;
        let (chip_bg, chip_border) = if glass {
            (
                if pal.dark { rgba(0, 0, 0, 0.35) } else { rgba(255, 255, 255, 0.35) },
                if pal.dark { rgba(255, 255, 255, 0.12) } else { rgba(255, 255, 255, 0.25) },
            )
        } else {
            (if pal.dark { hex(0x111111) } else { hex(0xFFFFFF) }, card_b)
        };

        let mut wrap = row().w_full().flex_wrap().justify_center().gap(12.0);
        for (i, (name, _amount)) in st.all_items.iter().take(st.shown).enumerate() {
            wrap = wrap.child(
                row()
                    .key(format!("sponsor-chip-{i}"))
                    .px(16.0)
                    .py(12.0)
                    .min_w(96.0)
                    .radius(48.0)
                    .continuous_corners()
                    .border(1.0, chip_border)
                    .fill(chip_bg)
                    .center()
                    .child(text(name.clone()).font(ts(14.0, 500.0)).color(label_c).align(Align::Center)),
            );
        }

        if glass {
            list_block = list_block.child(liquid_glass_card(wrap.padding(16.0), s, GlassCardOpts::default()));
        } else {
            list_block = list_block.child(wrap);
        }
    }

    root = root.child(list_block);
    root
}

pub(crate) fn poll(s: &mut AppState, _now: f64, tx: &mut Tx) -> bool {
    if !s.pages.settings.sponsor.inited && s.pages.settings.active_section != "sponsor" {
        return false;
    }
    let mut changed = false;
    if !s.pages.settings.sponsor.inited {
        s.pages.settings.sponsor.inited = true;
        s.pages.settings.sponsor.loading = true;
        s.pages.settings.sponsor.error = false;
        crate::api::spawn_call("settings.sponsors", "get_sponsors", serde_json::json!({}));
        changed = true;
    }

    if let Some(res) = s.take_query("settings.sponsors") {
        s.pages.settings.sponsor.loading = false;
        match res {
            Ok(v) => {
                let mut items = Vec::new();
                if let Some(arr) = v.get("list").and_then(|x| x.as_array()) {
                    for item in arr {
                        let name = item.get("name").and_then(|x| x.as_str()).unwrap_or("").to_string();
                        let amount = item.get("amount").and_then(|x| x.as_str()).unwrap_or("").to_string();
                        if !name.is_empty() {
                            items.push((name, amount));
                        }
                    }
                }
                s.pages.settings.sponsor.shown = items.len().min(SPONSOR_CHUNK_SIZE);
                s.pages.settings.sponsor.next_chunk_at_ms = c::unix_ms_now() + 33;
                s.pages.settings.sponsor.all_items = items;
                s.pages.settings.sponsor.error = false;
            }
            Err(_) => {
                s.pages.settings.sponsor.error = true;
                s.pages.settings.sponsor.all_items.clear();
            }
        }
        changed = true;
    }

    let (shown, total, next_at) = {
        let st = &s.pages.settings.sponsor;
        (st.shown, st.all_items.len(), st.next_chunk_at_ms)
    };
    if shown < total {
        let now_ms = c::unix_ms_now();
        if now_ms >= next_at {
            let next_shown = (shown + SPONSOR_CHUNK_SIZE).min(total);
            s.pages.settings.sponsor.shown = next_shown;
            s.pages.settings.sponsor.next_chunk_at_ms = now_ms + 33;
            if next_shown < total {
                tx.wake_at_unix(now_ms + 33);
            }
            changed = true;
        } else {
            tx.wake_at_unix(next_at);
        }
    }

    changed
}
