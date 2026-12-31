//! 1:1 Rune port target of `src/pages/SpeedTestPage.tsx`.

use rune::{col, el, icon, row, text, Color, El, GridTrack, LineCap, Path, Shape, ShapeGradient, Tx};
use serde_json::{json, Value};

use crate::api;
use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_LG, R_XL};
use crate::ui::{self, SelectOption};
use crate::widgets::{self, GlassCardOpts};

const MAX_POINTS: usize = 120;
const CHART_H: f32 = 300.0;

#[derive(Clone, Default)]
pub struct ServerInfo {
    pub id: String,
    pub name: String,
}

pub struct State {
    pub inited: bool,
    pub listener_id: u64,
    pub stage: String,
    pub ping: f64,
    pub jitter: f64,
    pub loss: f64,
    pub download: f64,
    pub upload: f64,
    pub servers: Vec<ServerInfo>,
    pub selected_server: String,
    pub dl_points: Vec<f64>,
    pub ul_points: Vec<f64>,
    pub running: bool,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            listener_id: 0,
            stage: "idle".to_string(),
            ping: 0.0,
            jitter: 0.0,
            loss: 0.0,
            download: 0.0,
            upload: 0.0,
            servers: Vec::new(),
            selected_server: "nuaa".to_string(),
            dl_points: Vec::new(),
            ul_points: Vec::new(),
            running: false,
        }
    }
}

fn ic(name: &str, size: f32, color: Color) -> El {
    icons::by_name(name)
        .map(|i| icon(i, size).color(color))
        .unwrap_or_else(|| el().size(size, size))
}

fn num_field(v: &Value, k: &str) -> f64 {
    v.get(k).and_then(|x| x.as_f64()).unwrap_or(0.0)
}

fn apply_progress(st: &mut State, payload: &Value) {
    let next_stage = payload.get("stage").and_then(|v| v.as_str()).unwrap_or("idle").to_string();
    let prev_stage = st.stage.clone();
    st.ping = num_field(payload, "pingMs");
    st.jitter = num_field(payload, "jitterMs");
    st.loss = num_field(payload, "packetLossPct");
    st.download = num_field(payload, "downloadMbps");
    st.upload = num_field(payload, "uploadMbps");
    st.stage = next_stage.clone();

    if next_stage == "download" && prev_stage != "download" {
        st.dl_points.clear();
    }
    if next_stage == "upload" && prev_stage != "upload" {
        st.ul_points.clear();
    }
    if next_stage == "download" && st.download > 0.0 {
        st.dl_points.push(st.download);
        if st.dl_points.len() > MAX_POINTS {
            st.dl_points.remove(0);
        }
    }
    if next_stage == "upload" && st.upload > 0.0 {
        st.ul_points.push(st.upload);
        if st.ul_points.len() > MAX_POINTS {
            st.ul_points.remove(0);
        }
    }
    if next_stage == "done" {
        st.running = false;
    }
}

fn stop_running_test(st: &mut State) {
    if st.running || (st.stage != "idle" && st.stage != "done") {
        api::call_bg("stop_speedtest", json!({}));
    }
    st.running = false;
    st.stage = "idle".to_string();
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let _ = cx;
    let st = &s.pages.speed_test;
    let pal = s.pal();
    let _accent = pal.accent;

    let badge = stage_badge(&st.stage, s);

    let mut main_col = col().w_full().gap(16.0);

    // Row 1: speed meters (3fr) + controls (2fr)
    let dl_active = st.stage == "download" || st.stage == "done";
    let ul_active = st.stage == "upload" || st.stage == "done";
    let meters = row()
        .w_full()
        .h_full()
        .justify_center()
        .items_center()
        .gap(16.0)
        .child(speed_meter("Download", &t("speedtest.download"), st.download, hex(0x38A169), dl_active, s))
        .child(speed_meter("Upload", &t("speedtest.upload"), st.upload, hex(0xA78BFA), ul_active, s));

    let controls = build_controls(st, s);
    let top_grid = el()
        .w_full()
        .grid_columns(&[GridTrack::new(0.0, 3.0), GridTrack::new(0.0, 2.0)])
        .gap(20.0)
        .items_stretch()
        .child(meters.grid_place(0, 1, 0, 1))
        .child(controls.grid_place(1, 1, 0, 1));
    main_col = main_col.child(top_grid);

    // Row 2: chart (3fr) + metrics (2fr)
    let chart_card = build_chart(st, s);
    let metrics = col()
        .w_full()
        .h_full()
        .gap(12.0)
        .child(metric_row("Timer", pal.accent, &t("speedtest.ping"), if st.ping > 0.0 { format!("{:.1}", st.ping) } else { "--".to_string() }, "ms", s).grow(1.0).min_h(0.0))
        .child(metric_row("Activity", hex(0xDD6B20), &t("speedtest.jitter"), if st.jitter > 0.0 { format!("{:.1}", st.jitter) } else { "--".to_string() }, "ms", s).grow(1.0).min_h(0.0))
        .child(metric_row("Network", hex(0xE53E3E), &t("speedtest.packetLoss"), format!("{:.1}", st.loss.max(0.0)), "%", s).grow(1.0).min_h(0.0));

    let bottom_grid = el()
        .w_full()
        .grid_columns(&[GridTrack::new(0.0, 3.0), GridTrack::new(0.0, 2.0)])
        .gap(20.0)
        .items_stretch()
        .child(chart_card.grid_place(0, 1, 0, 1))
        .child(metrics.grid_place(1, 1, 0, 1));
    main_col = main_col.child(bottom_grid);

    let glass_body = col().w_full().padding(20.0).child(main_col);
    let card = widgets::liquid_glass_card(glass_body, s, GlassCardOpts::default()).w_full();

    col()
        .w_full()
        .gap(20.0)
        .child(widgets::page_header_mb(&t("speedtest.title"), Some(badge), true, 0.0, s))
        .child(card)
}

fn stage_badge(stage: &str, s: &AppState) -> El {
    let pal = s.pal();
    if stage == "idle" {
        return ui::controls::badge_pill(t("speedtest.idle"), pal.accent.alpha(0.13), pal.accent);
    }
    let (label, bg, fg) = match stage {
        "ping" => (t("speedtest.ping"), pal.blue_bg, pal.blue),
        "download" => (t("speedtest.download"), pal.green_bg, pal.green),
        "upload" => (t("speedtest.upload"), pal.purple.alpha(0.15), pal.purple),
        _ => (t("speedtest.done"), pal.blue_bg, pal.blue),
    };
    ui::controls::badge_pill(label, bg, fg)
}

fn speed_meter(icn: &str, title: &str, value: f64, active_color: Color, active: bool, s: &AppState) -> El {
    let pal = s.pal();
    let dim = if active { 1.0 } else { 0.5 };
    let num_color = if active { pal.accent } else if pal.dark { hex(0xFFFFFF) } else { hex(0x000000) };
    col()
        .grow(1.0)
        .min_w(0.0)
        .items_center()
        .opacity(dim)
        .child(
            row()
                .gap(8.0)
                .items_center()
                .mb(8.0)
                .child(ic(icn, 18.0, if active { active_color } else { pal.text_secondary }))
                .child(text(title.to_string()).font(ts(14.0, 500.0)).color(pal.text_secondary)),
        )
        .child(
            row()
                .items_center()
                .justify_center()
                .gap(4.0)
                .child(text(format_speed(value)).font(ts_lh(44.0, 700.0, 1.1)).color(num_color))
                .child(text("Mbps").font(ts(14.0, 400.0)).color(pal.text_muted)),
        )
}

fn build_controls(st: &State, s: &AppState) -> El {
    let pal = s.pal();
    let running = st.running;
    let btn_bg = if running { hex(0xE53E3E) } else { pal.accent };
    let btn_fg = if running { Color::WHITE } else { pal.accent_fg };

    let btn_inner = if running {
        row()
            .items_center()
            .gap(8.0)
            .child(ui::controls::spinner(18.0, btn_fg, (s.now * 5.0) as f32 % 6.28))
            .child(text(t("speedtest.testing")).font(ts(16.0, 600.0)).color(btn_fg))
    } else {
        row()
            .items_center()
            .gap(8.0)
            .child(ic("Gauge", 20.0, btn_fg))
            .child(text(t("speedtest.start")).font(ts(16.0, 600.0)).color(btn_fg))
    };

    let start_stop = row()
        .w_full()
        .min_h(48.0)
        .radius(R_XL)
        .continuous_corners()
        .center()
        .fill(btn_bg)
        .hover(if s.glass_on { btn_bg.alpha(0.88) } else { pal.solidify_btn_hover(btn_bg, btn_bg.alpha(0.88)) })
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            if s.pages.speed_test.running {
                stop_running_test(&mut s.pages.speed_test);
            } else {
                let server = s.pages.speed_test.selected_server.clone();
                {
                    let st = &mut s.pages.speed_test;
                    st.stage = "ping".to_string();
                    st.ping = 0.0;
                    st.jitter = 0.0;
                    st.loss = 0.0;
                    st.download = 0.0;
                    st.upload = 0.0;
                    st.dl_points.clear();
                    st.ul_points.clear();
                }
                api::spawn_call("st.start", "start_speedtest", json!({
                    "config": { "threads": 16, "durationSecs": 6, "server": server }
                }));
            }
        })
        .child(btn_inner);

    let opts: Vec<SelectOption> = if st.servers.is_empty() {
        vec![SelectOption::new(st.selected_server.clone(), st.selected_server.clone())]
    } else {
        st.servers.iter().map(|srv| SelectOption::new(srv.id.clone(), srv.name.clone())).collect()
    };

    col()
        .w_full()
        .h_full()
        .gap(12.0)
        .justify_center()
        .child(start_stop)
        .child(
            row()
                .w_full()
                .items_center()
                .gap(8.0)
                .child(ic("Server", 15.0, pal.text_muted).shrink())
                .child(
                    el()
                        .grow(1.0)
                        .min_w(0.0)
                        .child(ui::custom_select("speedtest-server", &st.selected_server, &opts, 0.0, s, |s: &mut AppState, v: String, _tx: &mut Tx| {
                            s.pages.speed_test.selected_server = v;
                        })),
                ),
        )
        .child(text(t("speedtest.serverNote")).font(ts(12.0, 400.0)).color(pal.text_muted).wrap())
}

fn metric_row(icn: &str, color: Color, label: &str, value: String, unit: &str, s: &AppState) -> El {
    let pal = s.pal();
    row()
        .w_full()
        .px(12.0)
        .py(10.0)
        .radius(R_LG)
        .continuous_corners()
        .fill(if pal.dark { rgba(255, 255, 255, 0.03) } else { rgba(0, 0, 0, 0.03) })
        .border(1.0, pal.border)
        .items_center()
        .justify_between()
        .child(
            row().gap(8.0).items_center()
                .child(ic(icn, 16.0, color))
                .child(text(label.to_string()).font(ts(14.0, 400.0)).color(pal.text_secondary)),
        )
        .child(
            row().gap(4.0).items_center()
                .child(text(value).font(ts(18.0, 700.0)).color(pal.text))
                .child(text(unit.to_string()).font(ts(12.0, 400.0)).color(pal.text_muted)),
        )
}

fn build_chart(st: &State, s: &AppState) -> El {
    let pal = s.pal();
    let chart_bg = if pal.dark { rgba(255, 255, 255, 0.02) } else { rgba(0, 0, 0, 0.02) };
    let grid_color = if pal.dark { rgba(255, 255, 255, 0.08) } else { rgba(0, 0, 0, 0.08) };
    let label_color = if pal.dark { hex(0x666666) } else { hex(0x888888) };
    let accent = pal.accent;

    let dl: Vec<f32> = st.dl_points.iter().map(|v| *v as f32).collect();
    let ul: Vec<f32> = st.ul_points.iter().map(|v| *v as f32).collect();
    let show_dl = st.stage == "done" || st.stage == "download" || st.stage == "upload";
    let show_ul = st.stage == "done" || st.stage == "upload";
    let dot_stage = st.stage.clone();

    let mut max_y = 1.0f64;
    for v in st.dl_points.iter().chain(st.ul_points.iter()) {
        if *v > max_y {
            max_y = *v;
        }
    }
    max_y = (((max_y * 1.15) / 10.0).ceil() * 10.0).max(10.0);

    let pad_x = 12.0f32;
    let pad_top = 28.0f32;
    let pad_bottom = 40.0f32;
    let inner_h = CHART_H - pad_top - pad_bottom;

    let mut labels_layer = col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).w_full().h(CHART_H).inert();
    for r in [0.0f64, 0.2, 0.4, 0.6, 0.8, 1.0] {
        let y = CHART_H - pad_bottom - (r as f32) * inner_h;
        let val = max_y * r;
        let lbl = if (val - val.round()).abs() < 1e-6 { format!("{}", val.round() as i64) } else { format!("{:.1}", val) };
        labels_layer = labels_layer.child(
            row()
                .pin(None, Some((y - 18.0).max(0.0)), Some(8.0), None)
                .child(text(lbl).font(ts(11.0, 400.0)).color(label_color)),
        );
    }

    let canvas = el()
        .w_full()
        .h(CHART_H)
        .shape_with(move |sz: [f32; 2], _scale: f32| {
            let w = sz[0].max(20.0);
            let h = CHART_H;
            let inner_h = (h - pad_top - pad_bottom).max(1.0);
            let mut sh = Shape::new();
            for r in [0.0f32, 0.2, 0.4, 0.6, 0.8, 1.0] {
                let y = h - pad_bottom - r * inner_h;
                sh = sh.line([pad_x, y], [w - pad_x, y], 1.0, LineCap::Butt, grid_color);
            }

            let to_x = |i: usize, len: usize| -> f32 {
                if len <= 1 { pad_x } else { pad_x + (i as f32 / (len - 1) as f32) * (w - pad_x * 2.0) }
            };
            let max_y_f = max_y as f32;
            let to_y = |v: f32| -> f32 { h - pad_bottom - (v / max_y_f) * inner_h };

            if show_dl && !dl.is_empty() {
                let mut line_pts = Vec::with_capacity(dl.len());
                for (i, v) in dl.iter().enumerate() {
                    line_pts.push([to_x(i, dl.len()), to_y(*v)]);
                }
                let mut area_pts = line_pts.clone();
                area_pts.push([to_x(dl.len() - 1, dl.len()), h - pad_bottom]);
                area_pts.push([pad_x, h - pad_bottom]);
                let area = Path::new().polygon(area_pts).close();
                sh = sh.fill_path_gradient(&area, ShapeGradient::vertical(accent.alpha(0.35), accent.alpha(0.02)));
                sh = sh.stroke(line_pts, 2.5, accent);
            }

            if show_ul && !ul.is_empty() {
                let mut line_pts = Vec::with_capacity(ul.len());
                for (i, v) in ul.iter().enumerate() {
                    line_pts.push([to_x(i, ul.len()), to_y(*v)]);
                }
                let mut area_pts = line_pts.clone();
                area_pts.push([to_x(ul.len() - 1, ul.len()), h - pad_bottom]);
                area_pts.push([pad_x, h - pad_bottom]);
                let area = Path::new().polygon(area_pts).close();
                let purple = hex(0xA78BFA);
                sh = sh.fill_path_gradient(&area, ShapeGradient::vertical(purple.alpha(0.35), purple.alpha(0.02)));
                sh = sh.stroke(line_pts, 2.5, purple);
            }

            if dot_stage == "download" && !dl.is_empty() {
                let idx = dl.len() - 1;
                sh = sh.rounded_rect([to_x(idx, dl.len()) - 5.0, to_y(dl[idx]) - 5.0, 10.0, 10.0], 5.0, accent);
            } else if dot_stage == "upload" && !ul.is_empty() {
                let idx = ul.len() - 1;
                sh = sh.rounded_rect([to_x(idx, ul.len()) - 5.0, to_y(ul[idx]) - 5.0, 10.0, 10.0], 5.0, hex(0xA78BFA));
            }
            sh
        });

    row()
        .w_full()
        .radius(R_LG)
        .continuous_corners()
        .fill(chart_bg)
        .border(1.0, grid_color)
        .padding(8.0)
        .child(
            el()
                .w_full()
                .h(CHART_H)
                .child(canvas)
                .child(labels_layer),
        )
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    let _ = (now, tx);
    if !s.pages.speed_test.inited {
        s.pages.speed_test.inited = true;
        let lid = s.listen("speedtest-progress", |s: &mut AppState, payload: &Value| {
            if s.route != "/speedtest" {
                let st = &mut s.pages.speed_test;
                if st.running || st.stage == "download" || st.stage == "upload" || st.stage == "ping" {
                    stop_running_test(st);
                }
                return;
            }
            apply_progress(&mut s.pages.speed_test, payload);
        });
        s.pages.speed_test.listener_id = lid;
        api::spawn_call("st.servers", "get_speedtest_servers", json!({}));
        api::spawn_call("st.is_running", "is_speedtest_running", json!({}));
    }

    if s.route != "/speedtest" && (s.pages.speed_test.running || s.pages.speed_test.stage == "download" || s.pages.speed_test.stage == "upload") {
        stop_running_test(&mut s.pages.speed_test);
        return true;
    }

    let mut changed = false;
    if let Some(res) = s.take_query("st.servers") {
        if let Ok(v) = res {
            if let Some(arr) = v.as_array() {
                let mut list = Vec::new();
                for item in arr {
                    let id = item.get("id").and_then(|x| x.as_str()).unwrap_or("").to_string();
                    let name = item.get("name").and_then(|x| x.as_str()).unwrap_or(&id).to_string();
                    if !id.is_empty() {
                        list.push(ServerInfo { id, name });
                    }
                }
                if !list.is_empty() {
                    if !list.iter().any(|x| x.id == s.pages.speed_test.selected_server) {
                        s.pages.speed_test.selected_server = list[0].id.clone();
                    }
                    s.pages.speed_test.servers = list;
                }
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("st.is_running") {
        if let Ok(v) = res {
            if v.as_bool() == Some(true) {
                s.pages.speed_test.running = true;
            }
        }
        changed = true;
    }

    if let Some(res) = s.take_query("st.start") {
        if let Err(e) = res {
            s.pages.speed_test.running = false;
            s.pages.speed_test.stage = "idle".to_string();
            s.toast("error", e);
        } else {
            s.pages.speed_test.running = true;
        }
        changed = true;
    }

    changed
}

fn format_speed(mbps: f64) -> String {
    if mbps <= 0.0 {
        "0".to_string()
    } else if mbps < 1.0 {
        format!("{:.2}", mbps)
    } else if mbps < 100.0 {
        format!("{:.1}", mbps)
    } else {
        format!("{:.0}", mbps)
    }
}
