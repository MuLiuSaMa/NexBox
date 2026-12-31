//! 1:1 Rune port of `src/pages/BsodLogPage.tsx` (route `/bsod-log`).

use std::collections::{HashMap, HashSet};
use std::time::Duration;

use rune::{col, el, icon, row, text, Align, Color, Cx, El, GridTrack, TextEdit, Tx};
use serde::Deserialize;
use serde_json::json;

use crate::i18n::{t, tf};
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts};
use crate::ui;
use crate::widgets::{self, liquid_glass_card, GlassCardOpts};

use crate::pages::hardware::bridge::{self, drain_toasts};
use crate::pages::hardware::ui_kit::{
    self, badge_variant, glass_panel, mono_text, styled_input, tr, CardCfg, HwBtn, BtnKind, InputStyle,
};

// ---------------------------------------------------------------------------
// Types (serde field names verified against `src-tauri/src/bsod_log.rs`)
// ---------------------------------------------------------------------------

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct SysInfo {
    pub caption: String,
    pub build: String,
    pub last_boot: String,
    pub mem_total: u64,
    pub cpu_name: String,
    pub cpu_cores: u32,
    pub cpu_threads: u32,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct EventRecord {
    pub t: String,
    pub id: u32,
    pub prov: String,
    pub level: String,
    pub msg: String,
    pub group: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct DumpInfo {
    pub path: String,
    pub file_size: u64,
    pub mtime: String,
    pub format: String,
    pub bugcheck_hex: String,
    pub ok: bool,
    pub error: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct ArgExplain {
    pub hex: String,
    pub meaning: String,
    pub note: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct CrashRecord {
    pub time: String,
    pub code_hex: String,
    pub name: String,
    pub bugcheck_cn: String,
    pub severity: String,
    pub args: Vec<u64>,
    pub explains: Vec<ArgExplain>,
    pub causes: Vec<String>,
    pub fixes: Vec<String>,
    pub dump_path: String,
    pub dump_ok: bool,
    pub sources: Vec<String>,
    pub related: Vec<EventRecord>,
    pub confidence: f64,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Finding {
    pub severity: String,
    pub title: String,
    pub detail: String,
    pub evidence: Vec<String>,
    pub actions: Vec<String>,
    pub confidence: f64,
    pub tag: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct Summary {
    pub status: String,
    pub headline: String,
    pub sub: String,
    pub count_crashes: usize,
    pub count_whea_events: usize,
    pub count_suspects: usize,
    pub count_dumps_ok: usize,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default)]
pub struct BsodEvidence {
    pub system: SysInfo,
    pub dumps: Vec<DumpInfo>,
    pub events: Vec<EventRecord>,
    pub crashes: Vec<CrashRecord>,
    pub findings: Vec<Finding>,
    pub summary: Summary,
    pub generated_at: String,
}

pub struct State {
    pub inited: bool,
    pub data: Option<BsodEvidence>,
    pub loading: bool,
    pub error: Option<String>,
    pub event_filter: String,
    pub tab_index: usize,
    pub event_search: TextEdit,
    pub crash_open: HashSet<usize>,
    pub finding_open: HashMap<usize, bool>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            data: None,
            loading: false,
            error: None,
            event_filter: "all".to_string(),
            tab_index: 0,
            event_search: TextEdit::default(),
            crash_open: HashSet::new(),
            finding_open: HashMap::new(),
        }
    }
}

fn event_search_mut(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.bsod_log.event_search
}

fn fetch_data(s: &mut AppState) {
    s.pages.bsod_log.loading = true;
    s.pages.bsod_log.error = None;
    crate::api::spawn_call("bsod.evidence", "bsod_collect_evidence", json!({}));
}

fn format_bytes(b: u64) -> String {
    if b == 0 {
        return "--".to_string();
    }
    let gb = b as f64 / (1024.0 * 1024.0 * 1024.0);
    if gb >= 1.0 {
        return format!("{} GB", bridge::to_fixed(gb, 2));
    }
    let mb = b as f64 / (1024.0 * 1024.0);
    if mb >= 1.0 {
        return format!("{} MB", bridge::to_fixed(mb, 1));
    }
    format!("{} KB", bridge::to_fixed(b as f64 / 1024.0, 1))
}

fn sev_badge(severity: &str, s: &AppState) -> El {
    let scheme = match severity {
        "critical" => "red",
        "high" => "orange",
        "medium" => "yellow",
        "low" => "gray",
        "info" => "blue",
        _ => "gray",
    };
    let key = format!("bsodLog.severity.{}", severity);
    let label = tr(&key, severity);
    badge_variant(label, scheme, "subtle", 12.0, 8.0, 2.0, 12.0, s)
}

fn copy_btn(text_to_copy: &str, s: &AppState) -> El {
    let pal = s.pal();
    let txt = text_to_copy.to_string();
    let tip = t("bsodLog.copy");
    let copied = t("bsodLog.copied");
    row()
        .size(24.0, 24.0)
        .radius(999.0)
        .center()
        .shrink_by(0.0)
        .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
        .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
        .help(tip)
        .on_press(move |s: &mut AppState, tx: &mut Tx| {
            tx.copy(txt.clone());
            s.toast("success", copied.clone());
        })
        .child(icon(&icons::Copy, 12.0).color(s.pal().text_muted))
}

fn crash_block(idx: usize, c: &CrashRecord, s: &AppState) -> El {
    let pal = s.pal();
    let heading_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let sub_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let divider_c = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };
    let open = s.pages.bsod_log.crash_open.contains(&idx);

    let tracks = [
        GridTrack::fixed(52.0),
        GridTrack::new(110.0, 1.4),
        GridTrack::new(80.0, 0.9),
        GridTrack::new(100.0, 1.2),
        GridTrack::new(120.0, 1.6),
        GridTrack::new(80.0, 1.0),
        GridTrack::new(70.0, 0.8),
        GridTrack::new(80.0, 0.9),
    ];

    let td_text = |txt: String, mono: bool, col: Color, place: usize| -> El {
        let mut e = if mono { mono_text(txt, 14.0, 400.0, col) } else { text(txt).font(ts(14.0, 400.0)).color(col) };
        e = e.truncate();
        el().grid_place(place, 1, 0, 1).px(16.0).py(8.0).items_center().child(e)
    };

    let dump_status = if c.dump_ok {
        t("bsodLog.dumpParsed")
    } else if !c.dump_path.is_empty() {
        t("bsodLog.dumpNotParsed")
    } else {
        t("bsodLog.noDump")
    };

    let chev_ic: &'static rune::Icon = if open { &icons::ChevronDown } else { &icons::ChevronRight };

    let tr_row = el()
        .w_full()
        .grid_columns(&tracks)
        .items_center()
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            let set = &mut s.pages.bsod_log.crash_open;
            if !set.remove(&idx) {
                set.insert(idx);
            }
        })
        .child(el().grid_place(0, 1, 0, 1).px(12.0).py(8.0).child(icon(chev_ic, 14.0).color(heading_c)))
        .child(td_text(if c.time.is_empty() { "--".to_string() } else { c.time.clone() }, false, pal.text, 1))
        .child(td_text(if c.code_hex.is_empty() { "--".to_string() } else { c.code_hex.clone() }, true, heading_c, 2))
        .child(td_text(if c.name.is_empty() { t("bsodLog.unknownCode") } else { c.name.clone() }, false, heading_c, 3))
        .child(td_text(if c.bugcheck_cn.is_empty() { "--".to_string() } else { c.bugcheck_cn.clone() }, false, sub_c, 4))
        .child(td_text(dump_status, false, pal.text, 5))
        .child(td_text(format!("{}%", (c.confidence * 100.0).round() as i64), false, pal.text, 6))
        .child(el().grid_place(7, 1, 0, 1).px(16.0).py(8.0).items_center().child(sev_badge(&c.severity, s)));

    let mut wrapper = col().w_full().items_stretch().child(tr_row);

    if open {
        let detail_bg = if pal.dark { hex(0x111111) } else { hex(0xF7FAFC) };
        let mut v = col().w_full().gap(12.0).py(8.0).items_stretch();

        if !c.sources.is_empty() {
            let mut badges = row().flex_wrap().gap(8.0);
            for src in &c.sources {
                badges = badges.child(ui_kit::badge_default(src.clone(), "telegram", s));
            }
            v = v.child(
                col()
                    .w_full()
                    .items_start()
                    .child(text(t("bsodLog.sources")).font(ts(12.0, 600.0)).color(sub_c).mb(4.0))
                    .child(badges),
            );
        }

        if !c.args.is_empty() {
            let mut alist = col().w_full().gap(4.0).items_stretch();
            for (i, e) in c.explains.iter().enumerate() {
                let mut r = row().w_full().gap(8.0).items_center().flex_wrap()
                    .child(mono_text(format!("Arg{} = {}", i + 1, e.hex), 14.0, 400.0, heading_c).min_w(180.0))
                    .child(text(e.meaning.clone()).font(ts(14.0, 400.0)).color(sub_c).wrap());
                if !e.note.is_empty() {
                    r = r.child(ui_kit::badge_variant(e.note.clone(), "purple", "subtle", 12.0, 4.0, 0.0, 4.0, s));
                }
                alist = alist.child(r);
            }
            v = v.child(
                col()
                    .w_full()
                    .items_start()
                    .child(text(t("bsodLog.argMeaning")).font(ts(12.0, 600.0)).color(sub_c).mb(4.0))
                    .child(alist),
            );
        }

        if !c.causes.is_empty() {
            let mut clist = col().w_full().gap(4.0).items_stretch();
            for cs in &c.causes {
                clist = clist.child(text(format!("· {}", cs)).font(ts(14.0, 400.0)).color(heading_c).wrap());
            }
            v = v.child(
                col()
                    .w_full()
                    .items_start()
                    .child(text(t("bsodLog.causes")).font(ts(12.0, 600.0)).color(sub_c).mb(4.0))
                    .child(clist),
            );
        }

        if !c.fixes.is_empty() {
            let mut flist = col().w_full().gap(4.0).items_stretch();
            for fx in &c.fixes {
                flist = flist.child(
                    row()
                        .w_full()
                        .justify_between()
                        .items_start()
                        .gap(8.0)
                        .child(text(format!("· {}", fx)).font(ts(14.0, 400.0)).color(heading_c).wrap().grow(1.0).min_w(0.0))
                        .child(copy_btn(fx, s)),
                );
            }
            v = v.child(
                col()
                    .w_full()
                    .items_start()
                    .child(text(t("bsodLog.fixes")).font(ts(12.0, 600.0)).color(sub_c).mb(4.0))
                    .child(flist),
            );
        }

        if !c.related.is_empty() {
            let mut rlist = col().w_full().gap(4.0).items_stretch();
            for e in c.related.iter().take(8) {
                rlist = rlist.child(
                    text(format!("{} ｜ {} #{} ｜ {}", e.t, e.prov, e.id, e.msg))
                        .font(ts(12.0, 400.0))
                        .color(sub_c)
                        .wrap(),
                );
            }
            v = v.child(
                col()
                    .w_full()
                    .items_start()
                    .child(text(t("bsodLog.relatedEvents")).font(ts(12.0, 600.0)).color(sub_c).mb(4.0))
                    .child(rlist),
            );
        }

        if !c.dump_path.is_empty() {
            v = v.child(
                col()
                    .w_full()
                    .pt(8.0)
                    .border_sides([1.0, 0.0, 0.0, 0.0], divider_c)
                    .child(text(format!("{}: {}", t("bsodLog.dumpPath"), c.dump_path)).font(ts(12.0, 400.0)).color(sub_c).wrap()),
            );
        }

        let detail_card = el()
            .w_full()
            .fill(detail_bg)
            .px(16.0)
            .py(8.0)
            .child(v);
        wrapper = wrapper.child(detail_card);
    }

    wrapper
}

fn finding_card(f: &Finding, index: usize, s: &AppState) -> El {
    let pal = s.pal();
    let heading_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x171923) };
    let sub_c = if pal.dark { hex(0xCCCCCC) } else { hex(0x4A5568) };
    let open = s.pages.bsod_log.finding_open.get(&index).copied().unwrap_or(f.severity == "critical" || f.severity == "high");

    let chev_ic: &'static rune::Icon = if open { &icons::ChevronDown } else { &icons::ChevronRight };

    let default_open = f.severity == "critical" || f.severity == "high";
    let toggle_btn = row()
        .size(24.0, 24.0)
        .radius(999.0)
        .center()
        .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
        .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
            let fm = &mut s.pages.bsod_log.finding_open;
            let cur = fm.get(&index).copied().unwrap_or(default_open);
            fm.insert(index, !cur);
        })
        .child(icon(chev_ic, 14.0).color(pal.text));

    let mut tag_row = row().gap(8.0).items_center().flex_wrap().grow(1.0).min_w(0.0)
        .child(text(format!("#{}", index + 1)).font(ts(14.0, 700.0)).color(sub_c).shrink_by(0.0))
        .child(sev_badge(&f.severity, s));
    if !f.tag.is_empty() {
        tag_row = tag_row.child(ui_kit::badge_variant(f.tag.clone(), "purple", "subtle", 12.0, 4.0, 0.0, 4.0, s));
    }
    tag_row = tag_row.child(text(f.title.clone()).font(ts(16.0, 600.0)).color(heading_c).wrap().grow(1.0).min_w(0.0));

    let header = row()
        .w_full()
        .justify_between()
        .items_start()
        .gap(8.0)
        .child(tag_row)
        .child(
            row()
                .gap(8.0)
                .items_center()
                .shrink_by(0.0)
                .child(ui_kit::badge_default(format!("{}%", (f.confidence * 100.0).round() as i64), "gray", s))
                .child(toggle_btn),
        );

    let mut body_col = col().w_full().items_stretch().child(header);

    if open {
        let mut inner = col().w_full().pl(4.0).gap(12.0).items_stretch()
            .child(text(f.detail.clone()).font(ts(14.0, 400.0)).color(sub_c).wrap());

        if !f.evidence.is_empty() {
            let mut elist = col().w_full().gap(4.0).items_stretch();
            for ev in &f.evidence {
                elist = elist.child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .items_start()
                        .child(text("·".to_string()).font(ts(14.0, 400.0)).color(sub_c).shrink_by(0.0))
                        .child(text(ev.clone()).font(ts(14.0, 400.0)).color(heading_c).wrap().grow(1.0).min_w(0.0))
                        .child(copy_btn(ev, s)),
                );
            }
            inner = inner.child(
                col()
                    .w_full()
                    .items_start()
                    .child(text(t("bsodLog.evidence")).font(ts(12.0, 600.0)).color(sub_c).mb(4.0))
                    .child(elist),
            );
        }

        if !f.actions.is_empty() {
            let mut alist = col().w_full().gap(4.0).items_stretch();
            for (i, act) in f.actions.iter().enumerate() {
                alist = alist.child(
                    row()
                        .w_full()
                        .gap(8.0)
                        .items_start()
                        .child(text(format!("{}.", i + 1)).font(ts(14.0, 400.0)).color(sub_c).shrink_by(0.0))
                        .child(text(act.clone()).font(ts(14.0, 400.0)).color(heading_c).wrap().grow(1.0).min_w(0.0))
                        .child(copy_btn(act, s)),
                );
            }
            inner = inner.child(
                col()
                    .w_full()
                    .items_start()
                    .child(text(t("bsodLog.actions")).font(ts(12.0, 600.0)).color(sub_c).mb(4.0))
                    .child(alist),
            );
        }

        body_col = body_col.child(col().w_full().pt(12.0).items_stretch().child(inner).transition(rune::Transition::opacity()));
    }

    glass_panel(body_col, CardCfg { pad: 20.0, ..Default::default() }, s)
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.bsod_log;
    let heading_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x1A202C) };
    let sub_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };

    // Right actions wrapped in small liquid glass card (Rule 9).
    let open_dir_btn = HwBtn::new(t("bsodLog.openDumpDir"))
        .size_sm()
        .kind(BtnKind::Ghost)
        .icon(icon(&icons::FolderOpen, 16.0).color(heading_c))
        .build(s, |_s: &mut AppState, _tx: &mut Tx| {
            crate::api::spawn_call("bsod.open_dir", "bsod_open_dump_dir", json!({}));
        });
    let refresh_btn = HwBtn::new(t("bsodLog.refresh"))
        .size_sm()
        .kind(BtnKind::Ghost)
        .icon(icon(&icons::RefreshCw, 16.0).color(heading_c))
        .disabled(st.loading)
        .loading(st.loading)
        .loading_text(t("bsodLog.collecting"))
        .build(s, |s: &mut AppState, _tx: &mut Tx| fetch_data(s));

    let right_card = liquid_glass_card(
        row().padding(4.0).gap(4.0).items_center().child(open_dir_btn).child(refresh_btn),
        s,
        GlassCardOpts { radius: 32.0, ..Default::default() },
    );

    let mut root = col()
        .w_full()
        .pt(32.0)
        .pb(32.0)
        .items_stretch()
        .child(widgets::page_header_mb(&t("bsodLog.title"), Some(right_card), true, 24.0, s));

    if st.loading && st.data.is_none() {
        root = root.child(
            col()
                .w_full()
                .py(80.0)
                .items_center()
                .gap(16.0)
                .child(ui::spinner(48.0, pal.accent, bridge::spin_angle(s.now)))
                .child(text(t("bsodLog.collecting")).font(ts(16.0, 400.0)).color(sub_c)),
        );
    }

    if let Some(err) = st.error.as_ref() {
        let retry = HwBtn::new(t("bsodLog.retry"))
            .size_sm()
            .kind(BtnKind::SolidGray)
            .build(s, |s: &mut AppState, _tx: &mut Tx| fetch_data(s));
        let err_card = glass_panel(
            col()
                .w_full()
                .items_center()
                .gap(12.0)
                .child(icon(&icons::AlertTriangle, 32.0).color(hex(0xE53E3E)))
                .child(text(t("bsodLog.loadError")).font(ts(16.0, 500.0)).color(hex(0xF56565)))
                .child(text(err.clone()).font(ts(14.0, 400.0)).color(sub_c).wrap().align(Align::Center))
                .child(retry),
            CardCfg { pad: 24.0, ..Default::default() },
            s,
        );
        root = root.child(col().w_full().mb(24.0).child(err_card));
    }

    if let Some(d) = st.data.as_ref() {
        let mut data_col = col().w_full().gap(24.0).items_stretch();

        // Summary card.
        let (status_ic, status_c): (&'static rune::Icon, Color) = match d.summary.status.as_str() {
            "ok" => (&icons::Info, hex(0x48BB78)),
            "warn" => (&icons::AlertTriangle, hex(0xECC94B)),
            _ => (&icons::AlertTriangle, hex(0xF56565)),
        };
        let status_c = if d.summary.status == "alert" { hex(0xF56565) } else { status_c };

        let last_boot_str = if d.system.last_boot.is_empty() { "--".to_string() } else { d.system.last_boot.clone() };
        let mem_gb_str = format!("{} GB", bridge::to_fixed(d.system.mem_total as f64 / (1024.0 * 1024.0 * 1024.0), 1));

        let kv_inline = |label: String, val: String| -> El {
            col()
                .grow(1.0)
                .min_w(0.0)
                .child(
                    row()
                        .w_full()
                        .flex_wrap()
                        .child(text(format!("{}: ", label)).font(ts(14.0, 400.0)).color(sub_c))
                        .child(text(val).font(ts(14.0, 400.0)).color(heading_c)),
                )
        };
        let sys_border = if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) };

        let summary_inner = col()
            .w_full()
            .gap(12.0)
            .items_stretch()
            .child(
                row()
                    .w_full()
                    .justify_between()
                    .items_center()
                    .flex_wrap()
                    .gap(8.0)
                    .child(
                        row()
                            .gap(12.0)
                            .items_center()
                            .child(el().size(22.0, 22.0).center().child(icon(status_ic, 22.0).color(status_c)))
                            .child(
                                col()
                                    .items_start()
                                    .child(text(d.summary.headline.clone()).font(ts(18.0, 700.0)).color(heading_c).wrap())
                                    .child(text(d.summary.sub.clone()).font(ts(14.0, 400.0)).color(sub_c).wrap()),
                            ),
                    )
                    .child(text(format!("{}: {}", t("bsodLog.generatedAt"), d.generated_at)).font(ts(12.0, 400.0)).color(sub_c)),
            )
            .child(
                col()
                    .w_full()
                    .pt(12.0)
                    .border_sides([1.0, 0.0, 0.0, 0.0], sys_border)
                    .child(
                        row()
                            .w_full()
                            .gap(8.0)
                            .items_start()
                            .child(kv_inline(t("bsodLog.os"), format!("{} {}", d.system.caption, d.system.build)))
                            .child(kv_inline(t("bsodLog.cpu"), format!("{} ({}C/{}T)", d.system.cpu_name, d.system.cpu_cores, d.system.cpu_threads)))
                            .child(kv_inline(t("bsodLog.memory"), mem_gb_str))
                            .child(kv_inline(t("bsodLog.lastBoot"), last_boot_str)),
                    ),
            );
        data_col = data_col.child(glass_panel(summary_inner, CardCfg { pad: 20.0, ..Default::default() }, s));

        // IslandTabs (5 tabs).
        let labels = vec![
            t("bsodLog.tabs.overview"),
            format!("{} ({})", t("bsodLog.tabs.crashes"), d.crashes.len()),
            format!("{} ({})", t("bsodLog.tabs.findings"), d.findings.len()),
            format!("{} ({})", t("bsodLog.tabs.events"), d.events.len()),
            format!("{} ({})", t("bsodLog.tabs.dumps"), d.dumps.len()),
        ];
        let label_refs: Vec<&str> = labels.iter().map(|s| s.as_str()).collect();
        let tabs_bar = ui::island_tab_bar("bsod-main-tabs", &label_refs, st.tab_index.min(4), s, cx, |s: &mut AppState, idx: usize, _tx: &mut Tx| {
            s.pages.bsod_log.tab_index = idx;
        });

        let tab_content = match st.tab_index.min(4) {
            0 => {
                let auto_c = if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };
                let metric = |val: String, label: String, c: Color| -> El {
                    glass_panel(
                        col()
                            .w_full()
                            .padding(16.0)
                            .items_center()
                            .child(text(val).font(ts(30.0, 700.0)).color(c))
                            .child(text(label).font(ts(14.0, 400.0)).color(sub_c)),
                        CardCfg { pad: 0.0, ..Default::default() },
                        s,
                    )
                };
                let m1c = if d.summary.count_crashes > 0 { hex(0xF56565) } else { auto_c };
                let m2c = if d.summary.count_whea_events > 0 { hex(0xED8936) } else { auto_c };
                let metrics_row = row()
                    .w_full()
                    .gap(16.0)
                    .items_stretch()
                    .child(col().grow(1.0).min_w(0.0).child(metric(d.summary.count_crashes.to_string(), t("bsodLog.metrics.crashes"), m1c)))
                    .child(col().grow(1.0).min_w(0.0).child(metric(d.summary.count_whea_events.to_string(), t("bsodLog.metrics.wheaEvents"), m2c)))
                    .child(col().grow(1.0).min_w(0.0).child(metric(d.summary.count_suspects.to_string(), t("bsodLog.metrics.suspects"), auto_c)))
                    .child(col().grow(1.0).min_w(0.0).child(metric(d.summary.count_dumps_ok.to_string(), t("bsodLog.metrics.dumps"), auto_c)));

                let mut ov = col().w_full().gap(20.0).items_stretch().child(metrics_row);

                if let Some(c0) = d.crashes.first() {
                    let latest_inner = col()
                        .w_full()
                        .gap(8.0)
                        .items_start()
                        .child(text(t("bsodLog.latestCrash")).font(ts(14.0, 600.0)).color(sub_c))
                        .child(
                            row()
                                .gap(12.0)
                                .items_center()
                                .flex_wrap()
                                .child(sev_badge(&c0.severity, s))
                                .child(mono_text(c0.code_hex.clone(), 18.0, 400.0, heading_c))
                                .child(text(c0.name.clone()).font(ts(18.0, 700.0)).color(heading_c)),
                        )
                        .child(text(c0.bugcheck_cn.clone()).font(ts(14.0, 400.0)).color(sub_c).wrap())
                        .child(text(format!("{}: {}", t("bsodLog.atTime"), c0.time)).font(ts(12.0, 400.0)).color(sub_c));
                    ov = ov.child(glass_panel(latest_inner, CardCfg { pad: 20.0, ..Default::default() }, s));
                }

                for (i, f) in d.findings.iter().take(3).enumerate() {
                    ov = ov.child(finding_card(f, i, s));
                }
                ov
            }
            1 => {
                if d.crashes.is_empty() {
                    glass_panel(
                        col()
                            .w_full()
                            .items_center()
                            .gap(12.0)
                            .child(icon(&icons::Info, 32.0).color(sub_c))
                            .child(text(t("bsodLog.empty.noCrash")).font(ts(16.0, 400.0)).color(sub_c)),
                        CardCfg { pad: 40.0, ..Default::default() },
                        s,
                    )
                } else {
                    let tracks = [
                        GridTrack::fixed(52.0),
                        GridTrack::new(110.0, 1.4),
                        GridTrack::new(80.0, 0.9),
                        GridTrack::new(100.0, 1.2),
                        GridTrack::new(120.0, 1.6),
                        GridTrack::new(80.0, 1.0),
                        GridTrack::new(70.0, 0.8),
                        GridTrack::new(80.0, 0.9),
                    ];
                    let th_labels = [
                        "".to_string(),
                        t("bsodLog.col.time"),
                        t("bsodLog.col.code"),
                        t("bsodLog.col.name"),
                        t("bsodLog.col.meaning"),
                        t("bsodLog.col.dump"),
                        t("bsodLog.col.confidence"),
                        t("bsodLog.col.severity"),
                    ];
                    let mut thead = el().w_full().grid_columns(&tracks).items_center();
                    for (ci, lbl) in th_labels.iter().enumerate() {
                        thead = thead.child(
                            el()
                                .grid_place(ci, 1, 0, 1)
                                .px(16.0)
                                .py(4.0)
                                .child(text(lbl.to_uppercase()).font(ts(12.0, 700.0)).color(heading_c).truncate()),
                        );
                    }
                    let mut body_rows = col().w_full().items_stretch().child(thead);
                    for (i, c) in d.crashes.iter().enumerate() {
                        body_rows = body_rows.child(crash_block(i, c, s));
                    }
                    glass_panel(
                        col().w_full().scroll_x().child(col().min_w(820.0).w_full().child(body_rows)),
                        CardCfg { pad: 0.0, overflow_hidden: true, ..Default::default() },
                        s,
                    )
                }
            }
            2 => {
                if d.findings.is_empty() {
                    col().w_full().child(text(t("bsodLog.empty.noFindings")).font(ts(16.0, 400.0)).color(sub_c))
                } else {
                    let mut fc = col().w_full().gap(16.0).items_stretch();
                    for (i, f) in d.findings.iter().enumerate() {
                        fc = fc.child(finding_card(f, i, s));
                    }
                    fc
                }
            }
            3 => {
                let filtered: Vec<&EventRecord> = if st.event_filter == "all" {
                    d.events.iter().collect()
                } else {
                    d.events.iter().filter(|e| e.group == st.event_filter).collect()
                };

                let mut filter_row = row().w_full().flex_wrap().items_center().gap(8.0);
                for g in ["all", "crash", "whea", "disk"] {
                    let is_sel = st.event_filter == g;
                    let btn = if is_sel {
                        HwBtn::new(t(&format!("bsodLog.eventGroups.{}", g)))
                            .size_xs()
                            .radius(24.0)
                            .standard_round()
                            .kind(BtnKind::Accent)
                            .build(s, move |s: &mut AppState, _tx: &mut Tx| {
                                s.pages.bsod_log.event_filter = g.to_string();
                            })
                    } else {
                        HwBtn::new(t(&format!("bsodLog.eventGroups.{}", g)))
                            .size_xs()
                            .radius(24.0)
                            .standard_round()
                            .kind(BtnKind::Ghost)
                            .fg(pal.accent)
                            .build(s, move |s: &mut AppState, _tx: &mut Tx| {
                                s.pages.bsod_log.event_filter = g.to_string();
                            })
                    };
                    filter_row = filter_row.child(btn);
                }

                let in_cfg = InputStyle {
                    h: 26.0,
                    fs: 12.0,
                    px: 8.0,
                    pl: 8.0,
                    pr: 8.0,
                    radius: 12.0,
                    bg: if pal.dark { rgba(255, 255, 255, 0.04) } else { rgba(255, 255, 255, 0.7) },
                    border_c: if pal.dark { hex(0x333333) } else { hex(0xE2E8F0) },
                    text_c: heading_c,
                    placeholder_c: sub_c,
                    blur: false,
                    continuous: true,
                };
                filter_row = filter_row
                    .child(el().grow(1.0))
                    .child(
                        row()
                            .gap(4.0)
                            .items_center()
                            .child(icon(&icons::Search, 14.0).color(sub_c))
                            .child(el().w(220.0).shrink_by(0.0).child(styled_input(
                                "bsod-event-search",
                                &st.event_search,
                                &t("bsodLog.searchPlaceholder"),
                                &in_cfg,
                                s,
                                event_search_mut,
                            ))),
                    );

                let tracks = [
                    GridTrack::new(120.0, 1.2),
                    GridTrack::fixed(80.0),
                    GridTrack::new(120.0, 1.4),
                    GridTrack::new(70.0, 0.8),
                    GridTrack::new(220.0, 3.0),
                ];
                let th_labels = [
                    t("bsodLog.col.time"),
                    "ID".to_string(),
                    t("bsodLog.col.provider"),
                    t("bsodLog.col.level"),
                    t("bsodLog.col.message"),
                ];
                let mut thead = el().w_full().grid_columns(&tracks).items_center();
                for (ci, lbl) in th_labels.iter().enumerate() {
                    thead = thead.child(
                        el()
                            .grid_place(ci, 1, 0, 1)
                            .px(16.0)
                            .py(4.0)
                            .child(text(lbl.to_uppercase()).font(ts(12.0, 700.0)).color(heading_c).truncate()),
                    );
                }
                let mut tbody = col().w_full().items_stretch();
                for e in filtered.iter().take(500) {
                    let level_key = format!("bsodLog.levels.{}", e.level);
                    let level_txt = tr(&level_key, &e.level);
                    let tr_el = el()
                        .w_full()
                        .grid_columns(&tracks)
                        .items_center()
                        .child(el().grid_place(0, 1, 0, 1).px(16.0).py(8.0).child(text(e.t.clone()).font(ts(12.0, 400.0)).color(pal.text).nowrap()))
                        .child(el().grid_place(1, 1, 0, 1).px(16.0).py(8.0).child(mono_text(e.id.to_string(), 12.0, 400.0, pal.text)))
                        .child(el().grid_place(2, 1, 0, 1).px(16.0).py(8.0).child(text(e.prov.clone()).font(ts(12.0, 400.0)).color(pal.text).truncate()))
                        .child(el().grid_place(3, 1, 0, 1).px(16.0).py(8.0).child(text(level_txt).font(ts(12.0, 400.0)).color(pal.text)))
                        .child(el().grid_place(4, 1, 0, 1).px(16.0).py(8.0).child(text(e.msg.clone()).font(ts(12.0, 400.0)).color(sub_c).wrap()));
                    tbody = tbody.child(tr_el);
                }

                let table_card = glass_panel(
                    col().w_full().scroll_x().child(col().min_w(820.0).w_full().child(thead).child(tbody)),
                    CardCfg { pad: 0.0, overflow_hidden: true, ..Default::default() },
                    s,
                );

                let mut ev_col = col().w_full().gap(12.0).items_stretch().child(filter_row).child(table_card);
                if filtered.len() > 500 {
                    ev_col = ev_col.child(
                        text(tf("bsodLog.eventsTruncated", &[("count", &filtered.len().to_string())]))
                            .font(ts(12.0, 400.0))
                            .color(sub_c)
                            .w_full()
                            .align(Align::Center),
                    );
                }
                ev_col
            }
            _ => {
                if d.dumps.is_empty() {
                    glass_panel(
                        col()
                            .w_full()
                            .items_center()
                            .gap(12.0)
                            .child(icon(&icons::Info, 32.0).color(sub_c))
                            .child(text(t("bsodLog.empty.noDumps")).font(ts(16.0, 400.0)).color(sub_c)),
                        CardCfg { pad: 40.0, ..Default::default() },
                        s,
                    )
                } else {
                    let tracks = [
                        GridTrack::new(120.0, 1.2),
                        GridTrack::new(180.0, 2.2),
                        GridTrack::new(80.0, 0.9),
                        GridTrack::new(70.0, 0.8),
                        GridTrack::new(90.0, 1.0),
                        GridTrack::new(70.0, 0.8),
                        GridTrack::fixed(100.0),
                    ];
                    let th_labels = [
                        t("bsodLog.col.time"),
                        t("bsodLog.col.path"),
                        t("bsodLog.col.size"),
                        t("bsodLog.col.format"),
                        t("bsodLog.col.code"),
                        t("bsodLog.col.parsed"),
                        "".to_string(),
                    ];
                    let mut thead = el().w_full().grid_columns(&tracks).items_center();
                    for (ci, lbl) in th_labels.iter().enumerate() {
                        thead = thead.child(
                            el()
                                .grid_place(ci, 1, 0, 1)
                                .px(16.0)
                                .py(4.0)
                                .child(text(lbl.to_uppercase()).font(ts(12.0, 700.0)).color(heading_c).truncate()),
                        );
                    }
                    let mut tbody = col().w_full().items_stretch();
                    for dump in &d.dumps {
                        let parsed_txt = if dump.ok {
                            t("bsodLog.yes")
                        } else if !dump.error.is_empty() {
                            dump.error.clone()
                        } else {
                            t("bsodLog.no")
                        };
                        let p_path = dump.path.clone();
                        let reveal_btn = HwBtn::new(t("bsodLog.reveal"))
                            .size_xs()
                            .radius(24.0)
                            .standard_round()
                            .kind(BtnKind::Ghost)
                            .icon(icon(&icons::FolderOpen, 12.0).color(pal.text))
                            .build(s, move |_s: &mut AppState, _tx: &mut Tx| {
                                crate::api::spawn_call("bsod.reveal", "bsod_reveal_dump", json!({ "path": p_path }));
                            });

                        let tr_el = el()
                            .w_full()
                            .grid_columns(&tracks)
                            .items_center()
                            .child(el().grid_place(0, 1, 0, 1).px(16.0).py(8.0).child(text(dump.mtime.clone()).font(ts(12.0, 400.0)).color(pal.text).nowrap()))
                            .child(el().grid_place(1, 1, 0, 1).px(16.0).py(8.0).child(mono_text(dump.path.clone(), 12.0, 400.0, pal.text).max_w(280.0).truncate()))
                            .child(el().grid_place(2, 1, 0, 1).px(16.0).py(8.0).child(text(format_bytes(dump.file_size)).font(ts(12.0, 400.0)).color(pal.text)))
                            .child(el().grid_place(3, 1, 0, 1).px(16.0).py(8.0).child(ui_kit::badge_default(dump.format.clone(), "telegram", s)))
                            .child(el().grid_place(4, 1, 0, 1).px(16.0).py(8.0).child(mono_text(if dump.bugcheck_hex.is_empty() { "--".to_string() } else { dump.bugcheck_hex.clone() }, 12.0, 400.0, pal.text)))
                            .child(el().grid_place(5, 1, 0, 1).px(16.0).py(8.0).child(text(parsed_txt).font(ts(12.0, 400.0)).color(pal.text)))
                            .child(el().grid_place(6, 1, 0, 1).px(16.0).py(8.0).child(reveal_btn));
                        tbody = tbody.child(tr_el);
                    }
                    glass_panel(
                        col().w_full().scroll_x().child(col().min_w(920.0).w_full().child(thead).child(tbody)),
                        CardCfg { pad: 0.0, overflow_hidden: true, ..Default::default() },
                        s,
                    )
                }
            }
        };

        // React `IslandTabList mb={4}` -> 16px gap under the tab bar.
        let tabs_wrap = col()
            .w_full()
            .items_stretch()
            .child(tabs_bar.mb(16.0))
            .child(tab_content);
        data_col = data_col.child(tabs_wrap);
        root = root.child(data_col);
    }

    root
}

pub fn poll(s: &mut AppState, _now: f64, tx: &mut Tx) -> bool {
    if s.route != "/bsod-log" {
        return false;
    }
    let mut changed = false;
    if drain_toasts(s) {
        changed = true;
    }

    if !s.pages.bsod_log.inited {
        s.pages.bsod_log.inited = true;
        fetch_data(s);
        changed = true;
    }

    if let Some(res) = s.take_query("bsod.evidence") {
        s.pages.bsod_log.loading = false;
        match res {
            Ok(v) => match serde_json::from_value::<BsodEvidence>(v) {
                Ok(d) => s.pages.bsod_log.data = Some(d),
                Err(e) => s.pages.bsod_log.error = Some(e.to_string()),
            },
            Err(e) => s.pages.bsod_log.error = Some(e),
        }
        changed = true;
    }

    if let Some(res) = s.take_query("bsod.open_dir") {
        if let Err(e) = res {
            s.pages.bsod_log.error = Some(e);
            changed = true;
        }
    }

    if let Some(res) = s.take_query("bsod.reveal") {
        if let Err(e) = res {
            s.pages.bsod_log.error = Some(e);
            changed = true;
        }
    }

    if s.pages.bsod_log.loading {
        tx.wake_after(Duration::from_millis(50));
    }

    changed
}
