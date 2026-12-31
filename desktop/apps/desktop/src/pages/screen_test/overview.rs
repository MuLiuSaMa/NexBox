//! 1:1 port of `src/components/special/display-overview.tsx` (embedded in ScreenTestPage tab 0).

use std::f32::consts::PI;
use std::sync::OnceLock;
use std::time::Duration;

use rune::{
    col, el, icon, row, text, Align, El, LineCap, LineJoin, Path, Pixels, Shadow, Shape, Side, Spring,
    StrokeStyle, Tx,
};
use serde_json::{json, Value};

use crate::api;
use crate::i18n::{t, tf};
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_2XL, R_XL};
use crate::ui::{self, BtnSize, BtnVariant, SelectOption};
use crate::widgets::{self, GlassCardOpts};

const K: &str = "screenTest.overview";

fn tk(suffix: &str) -> String {
    format!("{K}.{suffix}")
}

// ===== Data models (backend `display_overview.rs` uses camelCase serde) =====

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[allow(dead_code)]
#[serde(default, rename_all = "camelCase")]
pub struct EdidInfo {
    pub valid: bool,
    pub manufacturer: String,
    pub product_id: String,
    pub model: Option<String>,
    pub serial: Option<String>,
    pub year: Option<i64>,
    pub week: Option<i64>,
    pub model_year: bool,
    pub version_major: u32,
    pub version_minor: u32,
    pub gamma: Option<f64>,
    pub digital: bool,
    pub color_modes: Vec<String>,
    pub range_hz: Option<Vec<f64>>,
    pub adaptive_sync_hz: Option<Vec<f64>>,
    pub wide_color: Vec<String>,
    pub hdr_formats: Vec<String>,
    pub hdr_pq: bool,
    pub issue: Option<Value>,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[allow(dead_code)]
#[serde(default, rename_all = "camelCase")]
pub struct GamutResult {
    pub name: String,
    pub coverage: f64,
    pub area_ratio: f64,
    pub points: Vec<[f64; 2]>,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[allow(dead_code)]
#[serde(default, rename_all = "camelCase")]
pub struct HdrInfo {
    pub queried: bool,
    pub legacy: bool,
    pub hdr_supported: bool,
    pub active_mode: u32,
    pub encoding: u32,
    pub bits_per_channel: u32,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[allow(dead_code)]
#[serde(default, rename_all = "camelCase")]
pub struct OverviewWarning {
    pub code: String,
    pub detail: Option<String>,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
#[allow(dead_code)]
#[serde(default, rename_all = "camelCase")]
pub struct DisplayOverviewData {
    pub device_name: String,
    pub interface_id: String,
    pub name: String,
    pub primary: bool,
    pub mirrored: bool,
    pub width: i64,
    pub height: i64,
    pub has_mode: bool,
    pub mode_width: u64,
    pub mode_height: u64,
    pub refresh_hz: u64,
    pub scale_percent: Option<u32>,
    pub native_width: Option<i64>,
    pub native_height: Option<i64>,
    pub connection_kind: String,
    pub physical_connector: String,
    pub physical_width_cm: Option<f64>,
    pub physical_height_cm: Option<f64>,
    pub size_inches: Option<f64>,
    pub dpi_x: Option<f64>,
    pub dpi_y: Option<f64>,
    pub primaries: Vec<[f64; 2]>,
    pub white_point: Option<[f64; 2]>,
    pub gamuts: Vec<GamutResult>,
    pub profile_path: String,
    pub edid: EdidInfo,
    pub hdr: HdrInfo,
    pub max_luminance_nits: Option<f64>,
    pub max_average_full_frame_luminance_nits: Option<f64>,
    pub min_luminance_nits: Option<f64>,
    pub warnings: Vec<OverviewWarning>,
}

// ===== CIE 1931 xy spectral locus =====

const LOCUS: [(f64, f64); 32] = [
    (0.1738, 0.0049), (0.1733, 0.0048), (0.1726, 0.0048), (0.1714, 0.0051), (0.1689, 0.0069),
    (0.1644, 0.0109), (0.1566, 0.0177), (0.144, 0.0297), (0.1241, 0.0578), (0.0913, 0.1327),
    (0.0454, 0.295), (0.0082, 0.5384), (0.0139, 0.7502), (0.0743, 0.8338), (0.1547, 0.8059),
    (0.2296, 0.7543), (0.3016, 0.6923), (0.3731, 0.6245), (0.4441, 0.5547), (0.5125, 0.4866),
    (0.5752, 0.4242), (0.627, 0.3725), (0.6658, 0.334), (0.6915, 0.3083), (0.7079, 0.292),
    (0.719, 0.2809), (0.726, 0.274), (0.73, 0.27), (0.732, 0.268), (0.7334, 0.2666),
    (0.734, 0.266), (0.7347, 0.2653),
];

const CHART_SIZE: f32 = 400.0;
const CHART_LEFT: f32 = 40.0;
const CHART_TOP: f32 = 20.0;
const LOCUS_PX_SIZE: usize = 400;

static LOCUS_RGBA: OnceLock<Vec<u8>> = OnceLock::new();

fn locus_rgba_bytes() -> &'static Vec<u8> {
    LOCUS_RGBA.get_or_init(|| {
        let n = LOCUS_PX_SIZE;
        let mut data = vec![0u8; n * n * 4];
        for y in 0..n {
            for x in 0..n {
                let cx = (x as f64 / n as f64) * 0.8;
                let cy = (1.0 - y as f64 / n as f64) * 0.9;
                let mut inside = false;
                let mut j = LOCUS.len() - 1;
                for i in 0..LOCUS.len() {
                    let (xi, yi) = LOCUS[i];
                    let (xj, yj) = LOCUS[j];
                    if (yi > cy) != (yj > cy) && cx < ((xj - xi) * (cy - yi)) / (yj - yi) + xi {
                        inside = !inside;
                    }
                    j = i;
                }
                if !inside || cy <= 0.0 {
                    continue;
                }
                let xx = cx / cy;
                let zz = (1.0 - cx - cy) / cy;
                // Exact formulas from React `locusImageUrl`.
                let r = 3.2406 * xx - 1.5372 - 0.4986 * zz;
                let g = -0.9689 * xx + 1.8758 + 0.0415 * zz;
                let b = 0.0557 * xx - 0.204 + 1.057 * zz;
                let max_v = 1.0f64.max(r).max(g).max(b);
                let gamma = |v: f64| -> u8 {
                    let c = (v / max_v).clamp(0.0, 1.0);
                    (255.0 * if c <= 0.0031308 { 12.92 * c } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 }).round() as u8
                };
                let off = (y * n + x) * 4;
                data[off] = gamma(r);
                data[off + 1] = gamma(g);
                data[off + 2] = gamma(b);
                data[off + 3] = 255;
            }
        }
        data
    })
}

fn chart_point(p: [f64; 2]) -> [f32; 2] {
    [
        (CHART_LEFT as f64 + (p[0] / 0.8) * CHART_SIZE as f64) as f32,
        (CHART_TOP as f64 + CHART_SIZE as f64 - (p[1] / 0.9) * CHART_SIZE as f64) as f32,
    ]
}

// ===== Formatting helpers =====

fn fmt_num(v: f64) -> String {
    if v.is_finite() && v.fract() == 0.0 {
        format!("{}", v as i64)
    } else {
        format!("{v}")
    }
}

fn format_nits_value(v: f64) -> String {
    let s = format!("{v:.4}");
    let t = s.trim_end_matches('0').trim_end_matches('.');
    if t.is_empty() || t == "-0" {
        "0".to_string()
    } else {
        t.to_string()
    }
}

fn not_provided() -> String {
    t(&tk("values.notProvided"))
}

fn mode_text(d: &DisplayOverviewData) -> String {
    if d.has_mode {
        format!("{} × {} · {} Hz", d.mode_width, d.mode_height, d.refresh_hz)
    } else {
        not_provided()
    }
}

fn scale_text(d: &DisplayOverviewData) -> String {
    match d.scale_percent {
        Some(p) => format!("{p}%"),
        None => not_provided(),
    }
}

fn connector_label(d: &DisplayOverviewData) -> String {
    match d.physical_connector.as_str() {
        "hdmi" => "HDMI".to_string(),
        "dvi" => "DVI".to_string(),
        "displayPort" => "DisplayPort".to_string(),
        "hd15" => t(&tk("values.connectorVga")),
        "analogTv" => t(&tk("values.connectorAnalogTv")),
        "lvds" => "LVDS".to_string(),
        "sdi" => "SDI".to_string(),
        _ => t(&tk("values.connectorUnknown")),
    }
}

fn connection_text(d: &DisplayOverviewData) -> String {
    if d.connection_kind == "internal" {
        return t(&tk("values.internalPanel"));
    }
    if d.connection_kind.is_empty() {
        return not_provided();
    }
    format!("{} · {}", connector_label(d), t(&tk("values.externalDisplay")))
}

fn size_text(d: &DisplayOverviewData) -> String {
    let (Some(inches), Some(w), Some(h)) = (d.size_inches, d.physical_width_cm, d.physical_height_cm) else {
        return not_provided();
    };
    let inches_s = format!("{inches:.1}");
    let w_s = format!("{w:.1}");
    let h_s = format!("{h:.1}");
    tf(&tk("values.inches"), &[("inches", &inches_s), ("width", &w_s), ("height", &h_s)])
}

fn dpi_text(d: &DisplayOverviewData) -> String {
    let (Some(x), Some(y)) = (d.dpi_x, d.dpi_y) else {
        return not_provided();
    };
    let xs = format!("{x:.1}");
    let ys = format!("{y:.1}");
    tf(&tk("values.ppi"), &[("x", &xs), ("y", &ys)])
}

fn date_text(edid: &EdidInfo) -> String {
    let Some(year) = edid.year else { return not_provided() };
    let ys = year.to_string();
    if edid.model_year {
        return tf(&tk("values.dateModelYear"), &[("year", &ys)]);
    }
    if let Some(week) = edid.week {
        let ws = week.to_string();
        return tf(&tk("values.dateWeek"), &[("year", &ys), ("week", &ws)]);
    }
    tf(&tk("values.dateYear"), &[("year", &ys)])
}

fn color_modes_text(edid: &EdidInfo) -> String {
    if edid.color_modes.is_empty() {
        return not_provided();
    }
    edid.color_modes
        .iter()
        .map(|m| if m == "Analog" { t(&tk("values.analogSignal")) } else { m.clone() })
        .collect::<Vec<_>>()
        .join(" / ")
}

fn range_text(edid: &EdidInfo) -> String {
    let Some(r) = &edid.range_hz else { return not_provided() };
    if r.len() < 2 {
        return not_provided();
    }
    let min_s = fmt_num(r[0]);
    let max_s = fmt_num(r[1]);
    tf(&tk("values.rangeHz"), &[("min", &min_s), ("max", &max_s)])
}

fn vrr_text(edid: &EdidInfo) -> String {
    let Some(r) = &edid.adaptive_sync_hz else { return t(&tk("values.adaptiveSyncUndeclared")) };
    if r.len() < 2 {
        return t(&tk("values.adaptiveSyncUndeclared"));
    }
    let min_s = fmt_num(r[0]);
    let max_s = fmt_num(r[1]);
    tf(&tk("values.freeSync"), &[("min", &min_s), ("max", &max_s)])
}

fn hdr_status_text(hdr: &HdrInfo) -> String {
    if !hdr.queried {
        return t(&tk("values.hdrUnavailable"));
    }
    if hdr.legacy {
        let support = if hdr.hdr_supported { t(&tk("values.supported")) } else { t(&tk("values.notReportedSupported")) };
        let active = if hdr.active_mode != 0 { t(&tk("values.enabled")) } else { t(&tk("values.disabled")) };
        return tf(&tk("values.legacyColor"), &[("support", &support), ("active", &active)]);
    }
    if !hdr.hdr_supported {
        return t(&tk("values.hdrUnsupported"));
    }
    t(&tk(if hdr.active_mode == 2 { "values.hdrOn" } else { "values.hdrOff" }))
}

fn encoding_name(encoding: u32) -> String {
    match encoding {
        0 => "RGB".to_string(),
        1 => "YCbCr 4:4:4".to_string(),
        2 => "YCbCr 4:2:2".to_string(),
        3 => "YCbCr 4:2:0".to_string(),
        _ => t(&tk("values.unknownEncoding")),
    }
}

fn signal_text(hdr: &HdrInfo) -> String {
    if !hdr.queried {
        return not_provided();
    }
    let enc = encoding_name(hdr.encoding);
    let bits = hdr.bits_per_channel.to_string();
    tf(&tk("values.signal"), &[("encoding", &enc), ("bits", &bits)])
}

fn nits_text(v: Option<f64>) -> String {
    let Some(v) = v else { return not_provided() };
    let val = format_nits_value(v);
    tf(&tk("values.nits"), &[("value", &val)])
}

const HDR_TIERS: [f64; 6] = [400.0, 500.0, 600.0, 1000.0, 1400.0, 2000.0];

fn hdr_tier_text(peak: Option<f64>) -> String {
    let Some(peak) = peak else { return t(&tk("values.hdrTierUnknown")) };
    let mut tier: Option<i32> = None;
    for &candidate in &HDR_TIERS {
        if peak >= candidate {
            tier = Some(candidate as i32);
        }
    }
    let Some(tier) = tier else { return t(&tk("values.hdrTierUnknown")) };
    let ts = tier.to_string();
    tf(&tk("values.hdrTierKnown"), &[("tier", &ts)])
}

fn gamut_summary(gamuts: &[GamutResult]) -> String {
    let srgb = gamuts.iter().find(|g| g.name == "sRGB");
    let p3 = gamuts.iter().find(|g| g.name == "DCI-P3");
    let (Some(srgb), Some(p3)) = (srgb, p3) else {
        return t(&tk("summary.noData"));
    };
    if !srgb.coverage.is_finite() || !p3.coverage.is_finite() {
        return t(&tk("summary.noData"));
    }
    let ss = format!("{:.1}", srgb.coverage);
    let ps = format!("{:.1}", p3.coverage);
    let vars = [("srgb", ss.as_str()), ("p3", ps.as_str())];
    if srgb.coverage >= 98.0 && p3.coverage >= 95.0 {
        tf(&tk("summary.wide"), &vars)
    } else if srgb.coverage >= 98.0 {
        tf(&tk("summary.standard"), &vars)
    } else if srgb.coverage >= 90.0 {
        tf(&tk("summary.most"), &vars)
    } else {
        tf(&tk("summary.limited"), &vars)
    }
}

fn gamut_explain_key(name: &str) -> &'static str {
    match name {
        "sRGB" => "srgb",
        "DCI-P3" => "dciP3",
        "Adobe RGB" => "adobeRgb",
        "NTSC (1953)" => "ntsc1953",
        "Rec.2020" => "rec2020",
        _ => "generic",
    }
}

fn monitor_summary(d: &DisplayOverviewData) -> String {
    let mut parts: Vec<String> = Vec::new();
    if d.primary {
        parts.push(t(&tk("primary")));
    }
    parts.push(if d.name.is_empty() { t(&tk("unknownMonitor")) } else { d.name.clone() });
    parts.push(mode_text(d));
    parts.push(format!("{} {}", t(&tk("scale")), scale_text(d)));
    parts.join(" · ")
}

fn coord_text(p: Option<&[f64; 2]>, fallback: &str) -> String {
    match p {
        Some(p) => format!("x {:.4} · y {:.4}", p[0], p[1]),
        None => fallback.to_string(),
    }
}

fn build_spec_rows(d: &DisplayOverviewData) -> Vec<(String, String)> {
    let np = not_provided();
    let manu = if d.edid.manufacturer.is_empty() { np.as_str() } else { d.edid.manufacturer.as_str() };
    let pid = if d.edid.product_id.is_empty() { np.as_str() } else { d.edid.product_id.as_str() };
    vec![
        (t(&tk("labels.manufacturerProduct")), format!("{manu} / {pid}")),
        (t(&tk("labels.connection")), connection_text(d)),
        (t(&tk("labels.screenSize")), size_text(d)),
        (t(&tk("labels.pixelDensity")), dpi_text(d)),
        (t(&tk("labels.refreshRange")), range_text(&d.edid)),
    ]
}

fn build_all_rows(d: &DisplayOverviewData) -> Vec<(String, String)> {
    let e = &d.edid;
    let np = not_provided();
    let nd = t(&tk("values.notDeclared"));
    let manu = if e.manufacturer.is_empty() { np.as_str() } else { e.manufacturer.as_str() };
    let pid = if e.product_id.is_empty() { np.as_str() } else { e.product_id.as_str() };
    let native_res = match (d.native_width, d.native_height) {
        (Some(w), Some(h)) => format!("{w} × {h}"),
        _ => np.clone(),
    };
    let edid_ver = if e.valid { format!("{}.{}", e.version_major, e.version_minor) } else { np.clone() };
    let gamma_s = e.gamma.map(|g| format!("{g:.2}")).unwrap_or_else(|| np.clone());
    let wide_c = if e.wide_color.is_empty() { nd.clone() } else { e.wide_color.join(" / ") };

    vec![
        (t(&tk("labels.manufacturerProduct")), format!("{manu} / {pid}")),
        (t(&tk("labels.model")), e.model.clone().unwrap_or_else(|| np.clone())),
        (t(&tk("labels.serial")), e.serial.clone().unwrap_or_else(|| np.clone())),
        (t(&tk("labels.manufactureDate")), date_text(e)),
        (t(&tk("labels.edidVersion")), edid_ver),
        (t(&tk("labels.nativeResolution")), native_res),
        (t(&tk("labels.connection")), connection_text(d)),
        (t(&tk("labels.screenSize")), size_text(d)),
        (t(&tk("labels.pixelDensity")), dpi_text(d)),
        (t(&tk("labels.red")), coord_text(d.primaries.get(0), &np)),
        (t(&tk("labels.green")), coord_text(d.primaries.get(1), &np)),
        (t(&tk("labels.blue")), coord_text(d.primaries.get(2), &np)),
        (t(&tk("labels.white")), coord_text(d.white_point.as_ref(), &np)),
        (t(&tk("labels.colorModes")), color_modes_text(e)),
        (t(&tk("labels.gamma")), gamma_s),
        (t(&tk("labels.refreshRange")), range_text(e)),
        (t(&tk("labels.variableRefresh")), vrr_text(e)),
        (t(&tk("labels.wideColor")), wide_c),
    ]
}

fn build_hdr_rows(d: &DisplayOverviewData) -> Vec<(String, String)> {
    let e = &d.edid;
    let nd = t(&tk("values.notDeclared"));
    let status_label = if d.hdr.queried && d.hdr.legacy {
        t(&tk("labels.advancedColorStatus"))
    } else {
        t(&tk("labels.hdrStatus"))
    };
    let mut rows = vec![(status_label, hdr_status_text(&d.hdr))];
    if d.hdr.queried {
        rows.push((t(&tk("labels.outputSignal")), signal_text(&d.hdr)));
    }
    rows.push((t(&tk("labels.hdrFormats")), if e.hdr_formats.is_empty() { nd } else { e.hdr_formats.join(" / ") }));
    rows.push((t(&tk("labels.peakBrightness")), nits_text(d.max_luminance_nits)));
    rows.push((t(&tk("labels.fullFrameBrightness")), nits_text(d.max_average_full_frame_luminance_nits)));
    rows.push((t(&tk("labels.minBrightness")), nits_text(d.min_luminance_nits)));
    rows.push((t(&tk("labels.displayHdrTier")), hdr_tier_text(d.max_luminance_nits)));
    rows
}

// ===== State & async loading =====

pub struct OverviewState {
    pub load_requested: bool,
    pub displays: Vec<DisplayOverviewData>,
    pub selected_index: usize,
    pub loading: bool,
    pub error: Option<String>,
    pub params_open: bool,
    pub hdr_open: bool,
    pub locus_px: Option<Pixels>,
    pub help_pending: Option<String>,
    pub help_pending_at: f64,
    pub help_open: Option<String>,
    pub help_trigger_hover: bool,
    pub help_pop_hover: bool,
    pub help_close_at: f64,
}

impl Default for OverviewState {
    fn default() -> Self {
        Self {
            load_requested: false,
            displays: Vec::new(),
            selected_index: 0,
            loading: true,
            error: None,
            params_open: false,
            hdr_open: true,
            locus_px: None,
            help_pending: None,
            help_pending_at: 0.0,
            help_open: None,
            help_trigger_hover: false,
            help_pop_hover: false,
            help_close_at: 0.0,
        }
    }
}

pub fn load_overview(s: &mut AppState) {
    s.pages.screen_test.overview.loading = true;
    s.pages.screen_test.overview.error = None;
    api::spawn_call("st.overview", "get_display_overview", json!({}));
}

pub fn poll_overview(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;

    if !s.pages.screen_test.overview.load_requested {
        s.pages.screen_test.overview.load_requested = true;
        load_overview(s);
        changed = true;
    }

    if let Some(res) = s.take_query("st.overview") {
        changed = true;
        match res {
            Ok(v) => {
                if let Ok(list) = serde_json::from_value::<Vec<DisplayOverviewData>>(v) {
                    let len = list.len();
                    let ov = &mut s.pages.screen_test.overview;
                    ov.displays = list;
                    ov.selected_index = if ov.selected_index < len { ov.selected_index } else { 0 };
                    ov.loading = false;
                    ov.error = None;
                } else {
                    let ov = &mut s.pages.screen_test.overview;
                    ov.loading = false;
                    ov.error = Some("decode get_display_overview failed".to_string());
                }
            }
            Err(e) => {
                let ov = &mut s.pages.screen_test.overview;
                ov.loading = false;
                ov.error = Some(e);
            }
        }
    }

    if s.pages.screen_test.overview.locus_px.is_none() {
        s.pages.screen_test.overview.locus_px = Some(Pixels::from_rgba(
            LOCUS_PX_SIZE as u32,
            LOCUS_PX_SIZE as u32,
            locus_rgba_bytes().clone(),
        ));
        changed = true;
    }

    // GamutHelp hover open/close timers (React openDelay=120ms, closeDelay=80ms).
    {
        let ov = &mut s.pages.screen_test.overview;
        if ov.help_pending.is_some() {
            if !ov.help_trigger_hover {
                ov.help_pending = None;
            } else if now >= ov.help_pending_at + 0.12 {
                ov.help_open = ov.help_pending.take();
                changed = true;
            }
        }
        if ov.help_open.is_some() && !ov.help_trigger_hover && !ov.help_pop_hover && now >= ov.help_close_at {
            ov.help_open = None;
            ov.help_pending = None;
            changed = true;
        }
        if ov.help_open.is_some() || ov.help_pending.is_some() {
            tx.wake_after(Duration::from_millis(30));
        }
    }

    if s.pages.screen_test.overview.loading {
        tx.wake_after(Duration::from_millis(50));
        changed = true;
    }

    changed
}

// ===== View =====

fn info_row_view(label: &str, value: &str, label_color: rune::Color, value_color: rune::Color) -> El {
    row()
        .w_full()
        .items_start()
        .gap(16.0)
        .child(text(label.to_string()).font(ts_lh(14.0, 400.0, 21.0)).color(label_color).w(136.0))
        .child(text(value.to_string()).font(ts_lh(14.0, 400.0, 21.0)).color(value_color).grow(1.0).min_w(0.0).wrap())
}

fn info_rows(rows: &[(String, String)], label_color: rune::Color, value_color: rune::Color, spacing: f32) -> El {
    let mut c = col().w_full().items_stretch().gap(spacing);
    for (l, v) in rows {
        c = c.child(info_row_view(l, v, label_color, value_color));
    }
    c
}

fn gamut_help_widget(name: &str, sub_color: rune::Color, text_color: rune::Color, pop_bg: rune::Color, card_border: rune::Color, s: &AppState) -> El {
    let trig_key = format!("st-gamut-help-{}", name.replace(|c: char| !c.is_ascii_alphanumeric(), "-"));
    let is_open = s.pages.screen_test.overview.help_open.as_deref() == Some(name);

    let mut wrap = el()
        .size(20.0, 20.0)
        .radius(10.0)
        .center()
        .key(trig_key.clone())
        .on_hover_change({
            let name = name.to_string();
            move |s: &mut AppState, hovered: bool, _tx: &mut Tx| {
                let now = s.now;
                let ov = &mut s.pages.screen_test.overview;
                if hovered {
                    ov.help_pending = Some(name.clone());
                    ov.help_pending_at = now;
                    ov.help_trigger_hover = true;
                } else {
                    ov.help_trigger_hover = false;
                    ov.help_close_at = now + 0.08;
                }
            }
        })
        .child(icon(&icons::CircleQuestionMark, 14.0).color(sub_color));

    if is_open {
        let explain = t(&tk(&format!("gamutExplain.{}", gamut_explain_key(name))));
        let mut card = col()
            .w(320.0)
            .max_w_frac(0.85)
            .radius(R_2XL)
            .continuous_corners()
            .fill(pop_bg)
            .box_shadow(Shadow { x: 0.0, y: 16.0, blur: 32.0, spread: 0.0, color: rgba(0, 0, 0, 0.22), inset: false })
            .padding(16.0)
            .on_hover_change(|s: &mut AppState, hovered: bool, _tx: &mut Tx| {
                let now = s.now;
                let ov = &mut s.pages.screen_test.overview;
                ov.help_pop_hover = hovered;
                if !hovered {
                    ov.help_close_at = now + 0.08;
                }
            })
            .child(text(name.to_string()).font(ts(14.0, 700.0)).color(text_color).mb(6.0))
            .child(text(explain).font(ts_lh(14.0, 400.0, 23.8)).color(text_color).wrap())
            .child(
                text(t(&tk("gamutHelpNote")))
                    .font(ts_lh(12.0, 400.0, 19.2))
                    .color(sub_color)
                    .mt(12.0)
                    .wrap(),
            );
        if s.glass_on {
            card = card.child(crate::glass::glow_border_overlay(R_2XL, crate::glass::glow_ring_color(&s.pal()), 1.5));
        } else {
            card = card.border(1.0, card_border);
        }
        let card = card
            .anchored_fit(&trig_key, Side::Right, Align::Start, 8.0)
            .anchored_round()
            .raise();
        wrap = wrap.child(card);
    }
    wrap
}

fn chromaticity_chart(s: &AppState, d: &DisplayOverviewData, cx: &mut rune::Cx<AppState>) -> El {
    let grid_color = if s.dark { rgba(255, 255, 255, 0.16) } else { rgba(0, 0, 0, 0.16) };
    let label_color = if s.dark { rgba(255, 255, 255, 0.6) } else { rgba(0, 0, 0, 0.55) };
    let mut sh = Shape::new();

    // Grid lines (10 horizontal, 9 vertical).
    for i in 0..10usize {
        let y = (CHART_TOP as f64 + CHART_SIZE as f64 - (i as f64 / 9.0) * CHART_SIZE as f64) as f32;
        sh = sh.line([CHART_LEFT, y], [CHART_LEFT + CHART_SIZE, y], 0.5, LineCap::Butt, grid_color);
    }
    for i in 0..9usize {
        let x = (CHART_LEFT as f64 + (i as f64 / 8.0) * CHART_SIZE as f64) as f32;
        sh = sh.line([x, CHART_TOP], [x, CHART_TOP + CHART_SIZE], 0.5, LineCap::Butt, grid_color);
    }

    // Reference dashed triangles (sRGB white, DCI-P3 yellow, NTSC cyan).
    for g in &d.gamuts {
        let color = match g.name.as_str() {
            "sRGB" => hex(0xFFFFFF),
            "DCI-P3" => hex(0xFFFF00),
            "NTSC (1953)" => hex(0x00FFFF),
            _ => continue,
        };
        let pts: Vec<[f32; 2]> = g.points.iter().map(|&p| chart_point(p)).collect();
        if pts.len() >= 3 {
            let mut path = Path::new().move_to(pts[0]);
            for p in &pts[1..] {
                path = path.line_to(*p);
            }
            path = path.close();
            let st = StrokeStyle::new().with_cap(LineCap::Butt).with_join(LineJoin::Miter).with_dash_array([4.0, 3.0]);
            sh = sh.stroke_path_styled(&path, 1.5, &st, color);
        }
    }

    // Monitor primaries triangle (#FF1493, 3px).
    if d.primaries.len() == 3 {
        let pts: Vec<[f32; 2]> = d.primaries.iter().map(|&p| chart_point(p)).collect();
        sh = sh.stroke_with(pts, true, 3.0, LineCap::Round, hex(0xFF1493));
    }

    // White point circle.
    if let Some(wp) = d.white_point {
        if wp[0] > 0.0 && wp[1] > 0.0 {
            let c = chart_point(wp);
            let r = 4.0f32;
            let mut path = Path::new();
            for k in 0..32usize {
                let a = (k as f32 / 32.0) * std::f32::consts::TAU;
                let p = [c[0] + a.cos() * r, c[1] + a.sin() * r];
                path = if k == 0 { path.move_to(p) } else { path.line_to(p) };
            }
            path = path.close();
            sh = sh.fill_path(&path, hex(0xFFFFFF)).stroke_path(&path, 1.0, LineCap::Butt, hex(0x000000));
        }
    }

    let sh = sh.view_box(460.0, 460.0);

    let mut inner = el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert();
    if let Some(px) = &s.pages.screen_test.overview.locus_px {
        let locus_box = el()
            .pin_frac(Some(40.0 / 460.0), Some(20.0 / 460.0), Some(20.0 / 460.0), Some(40.0 / 460.0))
            .pixels(px)
            .inert();
        inner = inner.child(locus_box);
    }
    inner = inner.child(el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).shape(sh).inert());

    // Axis labels inside the exact chart square.
    let cw = cx.layout("st-cie-chart").map(|r| r[2]).unwrap_or(340.0).max(1.0);
    let fs = (11.0 * cw / 460.0).max(6.5);
    let st_lbl = ts_lh(fs, 400.0, fs * 1.2);

    let mut labels = el().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).inert();
    for i in 0..10usize {
        let y_svg = CHART_TOP + CHART_SIZE - (i as f32 / 9.0) * CHART_SIZE;
        let label = format!("{:.1}", i as f32 / 10.0);
        labels = labels.child(
            el()
                .pin_frac(None, Some((y_svg - 6.0) / 460.0), Some(1.0 - (CHART_LEFT - 6.0) / 460.0), None)
                .w(32.0)
                .child(text(label).font(st_lbl).color(label_color).w_full().align(Align::End)),
        );
    }
    for i in 0..9usize {
        let x_svg = CHART_LEFT + (i as f32 / 8.0) * CHART_SIZE;
        let label = format!("{:.1}", i as f32 / 10.0);
        labels = labels.child(
            el()
                .pin_frac(Some(x_svg / 460.0), Some((CHART_TOP + CHART_SIZE + 7.0) / 460.0), None, None)
                .w(40.0)
                .offset(-20.0, 0.0)
                .child(text(label).font(st_lbl).color(label_color).w_full().align(Align::Center)),
        );
    }

    col().w_full().items_center().child(
        el()
            .key("st-cie-chart")
            .w_full()
            .max_w(340.0)
            .aspect_ratio(1.0)
            .inert()
            .child(inner)
            .child(labels),
    )
}

pub fn overview_view(s: &AppState, cx: &mut rune::Cx<AppState>) -> El {
    let ov = &s.pages.screen_test.overview;
    let text_color = if s.dark { hex(0xF2F2F2) } else { hex(0x1A202C) }; // gray.800
    let sub_color = if s.dark { hex(0x8C8C8C) } else { hex(0x718096) }; // gray.500
    let card_border = if s.dark { hex(0x303030) } else { hex(0xE2E8F0) }; // gray.200
    let subtle_bg = if s.dark { rgba(255, 255, 255, 0.04) } else { rgba(0, 0, 0, 0.03) };
    let hover_bg = if s.dark { rgba(255, 255, 255, 0.08) } else { rgba(0, 0, 0, 0.06) };
    let accent = s.accent;
    let pal = s.pal();

    if let Some(err) = &ov.error {
        if ov.displays.is_empty() {
            let msg = tf(&tk("loadFailed"), &[("error", err.as_str())]);
            return text(msg).font(ts(14.0, 400.0)).color(hex(0xF56565)).wrap();
        }
    }

    if ov.loading && ov.displays.is_empty() {
        return text(t(&tk("loading"))).font(ts(14.0, 400.0)).color(sub_color).wrap();
    }

    if ov.displays.is_empty() {
        return text(t(&tk("noDisplays"))).font(ts(14.0, 400.0)).color(sub_color).wrap();
    }

    let selected = &ov.displays[ov.selected_index.min(ov.displays.len() - 1)];
    let selected_idx_str = ov.selected_index.min(ov.displays.len() - 1).to_string();

    let mut root = col().w_full().items_stretch().gap(16.0);

    // 1) Monitor switcher + refresh button.
    let options: Vec<SelectOption> = ov.displays
        .iter()
        .enumerate()
        .map(|(i, d)| SelectOption::new(i.to_string(), monitor_summary(d)))
        .collect();
    let select_el = ui::custom_select(
        "st-overview-select",
        &selected_idx_str,
        &options,
        0.0,
        s,
        |s: &mut AppState, v: String, _tx: &mut Tx| {
            if let Ok(idx) = v.parse::<usize>() {
                let ov = &mut s.pages.screen_test.overview;
                let len = ov.displays.len();
                if len > 0 {
                    ov.selected_index = idx.min(len - 1);
                }
            }
        },
    );

    let refresh_ic = if ov.loading {
        ui::spinner(14.0, text_color, (s.now * 6.0) as f32)
    } else {
        icon(&icons::RefreshCw, 14.0).color(text_color)
    };
    let refresh_btn = ui::Button::new(t(&tk("refresh")))
        .icon(refresh_ic)
        .variant(BtnVariant::Outline)
        .size(BtnSize::Sm)
        .disabled(ov.loading)
        .radius(R_XL)
        .build(s, |s: &mut AppState, _tx: &mut Tx| {
            load_overview(s);
        });

    root = root.child(
        row()
            .w_full()
            .items_center()
            .gap(8.0)
            .child(el().grow(1.0).max_w(480.0).min_w(0.0).child(select_el))
            .child(refresh_btn),
    );

    if let Some(err) = &ov.error {
        let msg = tf(&tk("loadFailed"), &[("error", err.as_str())]);
        root = root.child(text(msg).font(ts(14.0, 400.0)).color(hex(0xF56565)).wrap());
    }

    // 2) Selected monitor header card.
    let sub_title = format!(
        "{}{}",
        if selected.primary { format!("{} · ", t(&tk("primary"))) } else { String::new() },
        mode_text(selected),
    );
    let header_card_body = row()
        .w_full()
        .items_center()
        .gap(16.0)
        .padding(20.0)
        .child(
            el().shrink().center().child(icon(&icons::Monitor, 40.0).color(accent).icon_stroke_scale(0.75)),
        )
        .child(
            col().grow(1.0).min_w(0.0).items_start().gap(4.0)
                .child(
                    text(if selected.name.is_empty() { t(&tk("unknownMonitor")) } else { selected.name.clone() })
                        .font(ts_lh(20.0, 700.0, 26.0))
                        .color(text_color)
                        .wrap(),
                )
                .child(text(sub_title).font(ts(14.0, 400.0)).color(sub_color).wrap()),
        )
        .child(
            col().items_end().gap(2.0)
                .child(text(t(&tk("scale"))).font(ts(12.0, 400.0)).color(sub_color))
                .child(text(scale_text(selected)).font(ts(16.0, 700.0)).color(text_color)),
        );
    root = root.child(widgets::liquid_glass_card(header_card_body, s, GlassCardOpts::default()).w_full());

    // 4) Two-column grid (lg breakpoint).
    let wide = cx.layout_with("st-ov-cols", |r| r[2] >= 992.0).unwrap_or(true);
    let wrap_col = |child: El| -> El {
        if wide {
            col().grow(1.0).min_w(0.0).items_stretch().child(child)
        } else {
            col().w_full().items_stretch().child(child)
        }
    };

    // Left column: specs + HDR.
    let spec_rows = build_spec_rows(selected);
    let all_rows = build_all_rows(selected);

    let params_hdr_bg = if s.glass_on { subtle_bg } else { pal.solidify_btn_bg(subtle_bg) };
    let params_hdr_hover = if s.glass_on { hover_bg } else { pal.solidify_btn_hover(params_hdr_bg, hover_bg) };
    let params_header = row()
        .w_full()
        .px(12.0)
        .py(10.0)
        .fill(params_hdr_bg)
        .hover(params_hdr_hover)
        .items_center()
        .justify_between()
        .focusable(true)
        .no_focus_ring()
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            let ov = &mut s.pages.screen_test.overview;
            ov.params_open = !ov.params_open;
        })
        .child(text(t(&tk("allParams"))).font(ts(14.0, 600.0)).color(text_color))
        .child(
            icon(&icons::ChevronDown, 16.0)
                .color(sub_color)
                .icon_rotation(if ov.params_open { PI } else { 0.0 })
                .motion(Spring::new(0.2, 0.0)),
        );

    let mut params_box = col()
        .w_full()
        .radius(R_XL)
        .continuous_corners()
        .border(1.0, card_border)
        .child(params_header);
    if ov.params_open {
        params_box = params_box.child(
            col().w_full()
                .child(el().w_full().h(1.0).fill(card_border))
                .child(el().w_full().padding(12.0).child(info_rows(&all_rows, sub_color, text_color, 10.0))),
        );
    }

    let specs_card_body = col()
        .w_full()
        .padding(20.0)
        .gap(16.0)
        .child(
            col().w_full().items_start()
                .child(text(t(&tk("specsTitle"))).font(ts(18.0, 700.0)).color(text_color))
                .child(text(t(&tk("specsSubtitle"))).font(ts(12.0, 400.0)).color(sub_color).mt(2.0)),
        )
        .child(info_rows(&spec_rows, sub_color, text_color, 10.0))
        .child(params_box);
    let specs_card = widgets::liquid_glass_card(specs_card_body, s, GlassCardOpts::default()).w_full();

    // HDR card.
    let hdr_summary = if selected.hdr.queried {
        format!("{}  ·  {}", hdr_status_text(&selected.hdr), signal_text(&selected.hdr))
    } else {
        hdr_status_text(&selected.hdr)
    };
    let hdr_header = row()
        .w_full()
        .items_center()
        .gap(12.0)
        .focusable(true)
        .no_focus_ring()
        .on_press(|s: &mut AppState, _tx: &mut Tx| {
            let ov = &mut s.pages.screen_test.overview;
            ov.hdr_open = !ov.hdr_open;
        })
        .child(icon(&icons::Sun, 24.0).color(accent))
        .child(
            col().grow(1.0).min_w(0.0).items_start().gap(2.0)
                .child(text(t(&tk("hdrTitle"))).font(ts(16.0, 700.0)).color(text_color))
                .child(text(hdr_summary).font(ts(12.0, 400.0)).color(sub_color).wrap()),
        )
        .child(
            icon(&icons::ChevronDown, 16.0)
                .color(sub_color)
                .icon_rotation(if ov.hdr_open { PI } else { 0.0 })
                .motion(Spring::new(0.2, 0.0)),
        );

    let mut hdr_content = col().w_full().gap(if ov.hdr_open { 16.0 } else { 0.0 }).child(hdr_header);
    if ov.hdr_open {
        let hdr_rows = build_hdr_rows(selected);
        let open_btn = ui::Button::new(t(&tk("openDisplaySettings")))
            .variant(BtnVariant::Outline)
            .size(BtnSize::Sm)
            .radius(R_XL)
            .build(s, |_s: &mut AppState, _tx: &mut Tx| {
                api::call_bg("open_system_browser", json!({ "url": "ms-settings:display" }));
            });
        hdr_content = hdr_content
            .child(info_rows(&hdr_rows, sub_color, text_color, 10.0))
            .child(text(t(&tk("hdrNote"))).font(ts_lh(12.0, 400.0, 19.2)).color(sub_color).wrap())
            .child(row().w_full().items_center().child(open_btn));
    }
    let hdr_card = widgets::liquid_glass_card(
        el().w_full().padding(20.0).child(hdr_content),
        s,
        GlassCardOpts::default(),
    )
    .w_full();

    let left_col = col().w_full().gap(16.0).child(specs_card).child(hdr_card);

    // Right column: summary + gamut.
    let summary_card = widgets::liquid_glass_card(
        col()
            .w_full()
            .padding(20.0)
            .gap(8.0)
            .child(
                row().items_center().gap(8.0)
                    .child(icon(&icons::Sparkles, 16.0).color(accent))
                    .child(text(t(&tk("summaryTitle"))).font(ts(14.0, 700.0)).color(text_color)),
            )
            .child(text(gamut_summary(&selected.gamuts)).font(ts_lh(14.0, 400.0, 23.8)).color(text_color).wrap())
            .child(text(t(&tk("summaryNote"))).font(ts(12.0, 400.0)).color(sub_color).wrap()),
        s,
        GlassCardOpts::default(),
    )
    .w_full();

    let chart_stack = chromaticity_chart(s, selected, cx);

    let table_header = col()
        .w_full()
        .child(
            row().w_full().items_center().gap(8.0).pb(8.0)
                .child(text(t(&tk("gamutReference"))).font(ts(12.0, 400.0)).color(sub_color).grow(1.0).min_w(0.0))
                .child(
                    text(t(&tk("gamutCoverage"))).font(ts(12.0, 400.0)).color(sub_color).w(76.0).align(Align::End),
                )
                .child(
                    text(t(&tk("gamutArea"))).font(ts(12.0, 400.0)).color(sub_color).w(76.0).align(Align::End),
                ),
        )
        .child(el().w_full().h(1.0).fill(card_border));

    let mut table = col().w_full().child(table_header);
    if selected.gamuts.is_empty() {
        table = table.child(
            el().py(12.0).child(text(t(&tk("gamutNoData"))).font(ts(14.0, 400.0)).color(sub_color).wrap()),
        );
    } else {
        for g in &selected.gamuts {
            let row_el = row()
                .w_full()
                .py(10.0)
                .items_center()
                .gap(8.0)
                .child(
                    row().grow(1.0).min_w(0.0).items_center().gap(6.0)
                        .child(text(g.name.clone()).font(ts(14.0, 400.0)).color(text_color).shrink().truncate())
                        .child(gamut_help_widget(&g.name, sub_color, text_color, s.pal().solid_modal_bg(), if s.glass_on { s.pal().dropdown_border } else { card_border }, s)),
                )
                .child(
                    text(format!("{:.1}%", g.coverage)).font(ts(14.0, 400.0)).color(text_color).w(76.0).align(Align::End),
                )
                .child(
                    text(format!("{:.1}%", g.area_ratio)).font(ts(14.0, 400.0)).color(text_color).w(76.0).align(Align::End),
                );
            table = table.child(
                col().w_full()
                    .child(row_el)
                    .child(el().w_full().h(1.0).fill(card_border)),
            );
        }
    }

    let gamut_card = widgets::liquid_glass_card(
        col()
            .w_full()
            .padding(20.0)
            .gap(16.0)
            .child(
                row().w_full().justify_between().items_center()
                    .child(text(t(&tk("gamutTitle"))).font(ts(18.0, 700.0)).color(text_color))
                    .child(text(t(&tk("gamutChartLabel"))).font(ts(12.0, 400.0)).color(sub_color)),
            )
            .child(chart_stack)
            .child(text(t(&tk("gamutLegend"))).font(ts(12.0, 400.0)).color(sub_color).wrap())
            .child(table)
            .child(text(t(&tk("gamutFootnote"))).font(ts(12.0, 400.0)).color(sub_color).wrap()),
        s,
        GlassCardOpts::default(),
    )
    .w_full();

    let right_col = col().w_full().gap(16.0).child(summary_card).child(gamut_card);

    let cols_container = if wide {
        row().w_full().gap(16.0).items_start().child(wrap_col(left_col)).child(wrap_col(right_col))
    } else {
        col().w_full().gap(16.0).child(wrap_col(left_col)).child(wrap_col(right_col))
    };
    root = root.child(el().key("st-ov-cols").w_full().child(cols_container));

    root
}
