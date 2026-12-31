//! 1:1 Rune port target of `src/pages/AudioEqPage.tsx`.

mod curve;
mod sliders;

use std::f32::consts::PI;

use rune::{col, el, icon, row, text, Color, Cx, El, GridTrack, TextEdit, Transition, Tx};
use serde_json::{json, Value};
use tokio::sync::mpsc;

use crate::api;
use crate::i18n::t;
use crate::icons;
use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh, R_3XL, R_LG, R_MD};
use crate::ui::{self, BtnSize, BtnVariant, SelectOption};
use crate::widgets::{self, GlassCardOpts};

const CUSTOM_PRESET_ID: &str = "__custom__";

const STORE_SELECTED: &str = "eq-selected-preset-id";
const STORE_BANDS: &str = "eq-current-bands";
const STORE_IMPORTED: &str = "eq-imported-preset-ids";
const STORE_SAVED: &str = "eq-saved-preset-ids";
const STORE_CUSTOM_BANDS: &str = "eq-custom-bands";
const STORE_PREAMP: &str = "eq-preamp";
const STORE_FX: &str = "eq-effects";
const STORE_DEVICE: &str = "eq-device";
const STORE_LAYOUT: &str = "eq-band-layout";

struct BandLayoutDef {
    count: usize,
    freqs: &'static [f64],
    ranges: Option<&'static [(f64, f64)]>,
    range_labels: Option<&'static [&'static str]>,
}

const LAYOUT_5_RANGES: &[(f64, f64)] = &[(62.0, 124.0), (126.0, 500.0), (501.0, 2000.0), (2010.0, 8000.0), (8010.0, 16000.0)];
const LAYOUT_5_LABELS: &[&str] = &["62-124", "126-500", "501-2k", "2.01k-8k", "8.01k-16k"];
const LAYOUT_10_RANGES: &[(f64, f64)] = &[
    (22.0, 41.0), (44.0, 81.0), (88.0, 162.0), (175.0, 325.0), (350.0, 650.0),
    (700.0, 1300.0), (1400.0, 2600.0), (2800.0, 5200.0), (5600.0, 10400.0), (11200.0, 20800.0),
];

const BAND_LAYOUTS: &[BandLayoutDef] = &[
    BandLayoutDef { count: 5, freqs: &[88.0, 251.0, 1001.0, 4010.0, 11320.0], ranges: Some(LAYOUT_5_RANGES), range_labels: Some(LAYOUT_5_LABELS) },
    BandLayoutDef {
        count: 10,
        freqs: &[31.25, 62.5, 125.0, 250.0, 500.0, 1000.0, 2000.0, 4000.0, 8000.0, 16000.0],
        ranges: Some(LAYOUT_10_RANGES),
        range_labels: None,
    },
    BandLayoutDef {
        count: 15,
        freqs: &[25.0, 40.0, 63.0, 100.0, 160.0, 250.0, 400.0, 630.0, 1000.0, 1600.0, 2500.0, 4000.0, 6300.0, 10000.0, 16000.0],
        ranges: None,
        range_labels: None,
    },
    BandLayoutDef {
        count: 20,
        freqs: &[20.0, 32.0, 40.0, 63.0, 80.0, 125.0, 160.0, 250.0, 315.0, 500.0, 630.0, 1000.0, 1200.0, 2000.0, 2500.0, 4000.0, 5000.0, 8000.0, 10000.0, 16000.0],
        ranges: None,
        range_labels: None,
    },
    BandLayoutDef {
        count: 31,
        freqs: &[
            20.0, 25.0, 32.0, 40.0, 50.0, 63.0, 80.0, 100.0, 125.0, 160.0, 200.0, 250.0, 315.0, 400.0, 500.0, 630.0,
            800.0, 1000.0, 1200.0, 1600.0, 2000.0, 2500.0, 3200.0, 4000.0, 5000.0, 6300.0, 8000.0, 10000.0, 12000.0, 16000.0, 20000.0,
        ],
        ranges: None,
        range_labels: None,
    },
];

fn layout_def(count: usize) -> &'static BandLayoutDef {
    BAND_LAYOUTS.iter().find(|l| l.count == count).unwrap_or(&BAND_LAYOUTS[1])
}

#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Band {
    pub freq: f64,
    pub gain: f64,
}

#[derive(Clone, Copy, Debug, Default, serde::Serialize, serde::Deserialize)]
pub struct EqEffects {
    #[serde(default)]
    pub clarity: f64,
    #[serde(default)]
    pub ambience: f64,
    #[serde(default)]
    pub width: f64,
    #[serde(default)]
    pub dynamics: f64,
    #[serde(default)]
    pub bass: f64,
}

#[derive(Clone, Debug, serde::Deserialize)]
pub struct EqPreset {
    pub id: String,
    pub name: String,
    #[serde(default)]
    pub bands: Vec<Band>,
    #[serde(default)]
    pub effects: Option<EqEffects>,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
pub struct DriverStatus {
    #[serde(default)]
    pub installed: bool,
    #[serde(default)]
    pub service_exists: bool,
    #[serde(default)]
    pub service_running: bool,
    #[serde(default)]
    pub device_name: String,
    #[serde(default)]
    pub needs_reboot: bool,
}

#[derive(Clone, Debug, Default, serde::Deserialize)]
pub struct AudioDevice {
    #[serde(default)]
    pub id: String,
    #[serde(default)]
    pub name: String,
    #[serde(default)]
    pub is_default: bool,
}

enum JobMsg {
    Loaded {
        driver: Option<DriverStatus>,
        engine_running: bool,
        presets: Vec<EqPreset>,
        devices: Vec<AudioDevice>,
        default_dev: String,
    },
    Devices(Vec<AudioDevice>),
    StatusTick { running: bool, default_dev: String },
    InstallResult { uninstall: bool, res: Result<String, String> },
    EngineStarted(Result<String, String>),
    EngineStopped(Result<(), String>),
    DeviceSwitched { running: bool, err: Option<String> },
    PresetApplied { name: String, res: Result<(), String> },
    PresetImported(Result<EqPreset, String>),
    PresetSavedNew(Result<EqPreset, String>, String),
    PresetSavedExisting(Result<(), String>, String),
    PresetExported(Result<(), String>, String),
    PresetDeleted(Result<(), String>, String, String),
}

pub struct State {
    pub inited: bool,
    pub loading: bool,
    pub driver: Option<DriverStatus>,
    pub engine_running: bool,
    pub presets: Vec<EqPreset>,
    pub selected_preset_id: String,
    pub layout_count: usize,
    pub bands: Vec<Band>,
    pub tab_index: usize,
    pub imported_ids: Vec<String>,
    pub saved_ids: Vec<String>,
    pub preset_name: TextEdit,
    pub preamp: f64,
    pub fx: EqEffects,
    pub devices: Vec<AudioDevice>,
    pub selected_device: String,
    pub last_default_device: String,
    pub installing: bool,
    pub uninstalling: bool,
    pub starting_engine: bool,
    pub importing: bool,
    pub device_switching: bool,
    pub save_modal_open: bool,
    pub delete_target: Option<(String, String)>,
    pub engine_sync_dirty: bool,
    pub engine_sync_now: bool,
    pub last_engine_sync: f64,
    pub last_status_poll: f64,
    pub spin_angle: f32,
    pub eq_driver_refresh_pending: bool,
    pub eq_presets_refresh_pending: bool,
    pub eq_pending_preset_id: Option<String>,
    job_tx: Option<mpsc::UnboundedSender<JobMsg>>,
    job_rx: Option<mpsc::UnboundedReceiver<JobMsg>>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            loading: true,
            driver: None,
            engine_running: false,
            presets: Vec::new(),
            selected_preset_id: String::new(),
            layout_count: 10,
            bands: BAND_LAYOUTS[1].freqs.iter().map(|f| Band { freq: *f, gain: 0.0 }).collect(),
            tab_index: 0,
            imported_ids: Vec::new(),
            saved_ids: Vec::new(),
            preset_name: TextEdit::default(),
            preamp: 0.0,
            fx: EqEffects::default(),
            devices: Vec::new(),
            selected_device: String::new(),
            last_default_device: String::new(),
            installing: false,
            uninstalling: false,
            starting_engine: false,
            importing: false,
            device_switching: false,
            save_modal_open: false,
            delete_target: None,
            engine_sync_dirty: false,
            engine_sync_now: false,
            last_engine_sync: 0.0,
            last_status_poll: 0.0,
            spin_angle: 0.0,
            eq_driver_refresh_pending: false,
            eq_presets_refresh_pending: false,
            eq_pending_preset_id: None,
            job_tx: None,
            job_rx: None,
        }
    }
}

fn tr(key: &str, fallback: &str) -> String {
    crate::i18n::get_raw(key).unwrap_or(fallback).to_string()
}

fn ic(name: &str, size: f32, color: Color) -> El {
    icons::by_name(name)
        .map(|i| icon(i, size).color(color))
        .unwrap_or_else(|| el().size(size, size))
}

fn layout_for_count(count: usize) -> &'static BandLayoutDef {
    layout_def(count)
}

fn map_bands_to_layout(source: &[Band], layout: &BandLayoutDef) -> Vec<Band> {
    let pairs: Vec<(f64, f64)> = source.iter().map(|b| (b.freq, b.gain)).collect();
    curve::interpolate_curve_to_layout(&pairs, layout.freqs)
        .into_iter()
        .map(|(freq, gain)| Band { freq, gain })
        .collect()
}

fn engine_bands_json(bands: &[Band]) -> Vec<[f64; 2]> {
    let pairs: Vec<(f64, f64)> = bands.iter().map(|b| (b.freq, b.gain)).collect();
    curve::engine_bands_json(&pairs)
}

pub fn save_bands_store(st: &State) {
    api::write_setting(STORE_BANDS, &st.bands);
    api::write_setting(STORE_SELECTED, &st.selected_preset_id);
    if st.selected_preset_id == CUSTOM_PRESET_ID {
        api::write_setting(STORE_CUSTOM_BANDS, &st.bands);
    }
}

fn fx_json(fx: &EqEffects) -> Value {
    json!({
        "clarity": fx.clarity,
        "ambience": fx.ambience,
        "width": fx.width,
        "dynamics": fx.dynamics,
        "bass": fx.bass,
    })
}

fn job_sender(st: &mut State) -> mpsc::UnboundedSender<JobMsg> {
    if st.job_tx.is_none() {
        let (tx, rx) = mpsc::unbounded_channel();
        st.job_tx = Some(tx);
        st.job_rx = Some(rx);
    }
    st.job_tx.clone().unwrap()
}

fn spawn_job<F>(st: &mut State, fut: F)
where
    F: std::future::Future<Output = JobMsg> + Send + 'static,
{
    let tx = job_sender(st);
    tokio::spawn(async move {
        let msg = fut.await;
        let _ = tx.send(msg);
        api::wake_ui();
    });
}

fn start_load_all(st: &mut State) {
    st.loading = true;
    spawn_job(st, async {
        let (d, eng, p, devs, def_dev) = tokio::join!(
            api::call("check_virtual_audio_driver", json!({})),
            api::call("get_eq_engine_status", json!({})),
            api::call("get_eq_presets", json!({})),
            api::call("list_audio_devices", json!({})),
            api::call("get_default_audio_device", json!({})),
        );
        let driver = d.ok().and_then(|v| serde_json::from_value::<DriverStatus>(v).ok());
        let engine_running = eng.ok().and_then(|v| v.get("running").and_then(|x| x.as_bool())).unwrap_or(false);
        let presets = p.ok().and_then(|v| serde_json::from_value::<Vec<EqPreset>>(v).ok()).unwrap_or_default();
        let devices = devs.ok().and_then(|v| serde_json::from_value::<Vec<AudioDevice>>(v).ok()).unwrap_or_default();
        let default_dev = def_dev.ok().and_then(|v| v.as_str().map(|s| s.to_string())).unwrap_or_default();
        JobMsg::Loaded { driver, engine_running, presets, devices, default_dev }
    });
}

fn apply_loaded(
    st: &mut State,
    driver: Option<DriverStatus>,
    engine_running: bool,
    presets: Vec<EqPreset>,
    devices: Vec<AudioDevice>,
    default_dev: String,
) {
    st.layout_count = api::read_setting::<usize>(STORE_LAYOUT)
        .filter(|c| BAND_LAYOUTS.iter().any(|l| l.count == *c))
        .unwrap_or(10);
    st.driver = driver;
    st.engine_running = engine_running;
    st.presets = presets;
    st.imported_ids = api::read_setting::<Vec<String>>(STORE_IMPORTED).unwrap_or_default();
    st.saved_ids = api::read_setting::<Vec<String>>(STORE_SAVED).unwrap_or_default();
    st.preamp = api::read_setting::<f64>(STORE_PREAMP).unwrap_or(0.0);
    st.fx = api::read_setting::<EqEffects>(STORE_FX).unwrap_or_default();
    st.devices = devices;
    let saved_dev = api::read_setting::<String>(STORE_DEVICE).unwrap_or_default();
    let saved_dev_trim = saved_dev.trim().to_string();
    if !saved_dev_trim.is_empty() && st.devices.iter().any(|d| d.name == saved_dev_trim) {
        st.selected_device = saved_dev_trim;
    } else {
        st.selected_device = st.devices.iter().find(|d| d.is_default).map(|d| d.name.clone()).unwrap_or_default();
    }
    if !default_dev.trim().is_empty() && !is_fxsound(&default_dev) {
        st.last_default_device = default_dev;
    } else if st.last_default_device.is_empty() {
        st.last_default_device = st.selected_device.clone();
    }

    let layout_ref = layout_for_count(st.layout_count);
    let saved_bands_opt = api::read_setting::<Vec<Band>>(STORE_BANDS);
    let saved_id = api::read_setting::<String>(STORE_SELECTED).unwrap_or_default();
    if st.presets.is_empty() {
        let src = saved_bands_opt.unwrap_or_default();
        st.bands = map_bands_to_layout(&src, layout_ref);
        st.loading = false;
        return;
    }
    if !saved_id.is_empty() {
        if saved_id == CUSTOM_PRESET_ID {
            st.selected_preset_id = CUSTOM_PRESET_ID.to_string();
            let src = saved_bands_opt.clone().unwrap_or_default();
            st.bands = map_bands_to_layout(&src, layout_ref);
            st.loading = false;
            return;
        }
        if let Some(found) = st.presets.iter().find(|p| p.id == saved_id).cloned() {
            st.selected_preset_id = found.id.clone();
            let src = saved_bands_opt.clone().unwrap_or(found.bands.clone());
            st.bands = map_bands_to_layout(&src, layout_ref);
            st.loading = false;
            return;
        }
    }
    let first = st.presets[0].clone();
    st.selected_preset_id = first.id.clone();
    let use_saved = saved_bands_opt.as_ref().map(|v| v.len() == layout_ref.count).unwrap_or(false);
    let src = if use_saved { saved_bands_opt.unwrap_or_default() } else { first.bands.clone() };
    st.bands = map_bands_to_layout(&src, layout_ref);
    st.loading = false;
}

fn is_fxsound(name: &str) -> bool {
    name.to_lowercase().contains("fxsound")
}

fn format_freq(freq: f64) -> String {
    if freq >= 1000.0 {
        let k = freq / 1000.0;
        if k >= 10.0 {
            format!("{:.0}k", k)
        } else {
            format!("{:.1}k", k)
        }
    } else {
        format!("{:.0}", freq.round())
    }
}

fn preset_icon_name(name: &str) -> &'static str {
    let lower = name.to_lowercase();
    if name.contains("人声") || lower.contains("voice") || lower.contains("vocal") {
        "Mic"
    } else if name.contains("低音") || name.contains("哈曼") || lower.contains("bass") {
        "Headphones"
    } else if name.contains("音乐") || lower.contains("music") {
        "Music"
    } else if name.contains("竞技") || name.contains("脚步") || name.contains("枪声") || lower.contains("gam") {
        "Gamepad2"
    } else {
        "Activity"
    }
}

fn build_fac_content(name: &str, fx: &EqEffects, bands: &[Band]) -> String {
    let midi = |v: f64| (v * 127.0).round() as i64;
    let on_off = |v: f64| if v > 0.0 { 1 } else { 0 };
    let bands_str: Vec<String> = bands
        .iter()
        .enumerate()
        .map(|(i, b)| format!("Band {}\n   {}: CF\n   {}: Boost/Cut", i + 1, b.freq, b.gain.round() as i64))
        .collect();
    format!(
        "CLASS1 : Effect Type\n9: Version\n{name}\n0: Double Params Flag\n1: Total number of elements\n{}: Main 0\n{}: Main 1\n0: Main 2\n{}: Main 3\n{}: Main 4\n{}: Main 5\n0: Element Number\n   0: Param 0\n   0: Param 1\n   0: Param 2\n   0: Param 3\n   0: Param 4\n   0: Param 5\n   0: Param 6\n7: Number of Application Dependent Integers\n0: Number of Application Dependent Reals\n0: Number of Application Dependent Strings\n{}: Integer[0]\n{}: Integer[1]\n{}: Integer[2]\n{}: Integer[3]\n{}: Integer[4]\n0: Integer[5]\n2: Integer[6]\n{}: Number of EQ Bands\n1: On/Off Flag\n{}",
        midi(fx.clarity),
        midi(fx.width),
        midi(fx.ambience),
        midi(fx.dynamics),
        midi(fx.bass),
        on_off(fx.clarity),
        on_off(fx.width),
        on_off(fx.ambience),
        on_off(fx.dynamics),
        on_off(fx.bass),
        bands.len(),
        bands_str.join("\n")
    )
}

fn start_engine_chain(st: &mut State, device_name: String, switch_mode: bool) {
    let layout_bands = engine_bands_json(&st.bands);
    let preamp = st.preamp;
    let fx = fx_json(&st.fx);
    if switch_mode {
        st.device_switching = true;
        st.selected_device = device_name.clone();
        api::write_setting(STORE_DEVICE, &device_name);
        spawn_job(st, async move {
            let _ = api::call("stop_eq_engine", json!({})).await;
            let started = api::call("start_eq_engine", json!({ "deviceName": device_name })).await;
            let mut err = None;
            match started {
                Ok(_) => {
                    let _ = api::call("update_eq_bands", json!({ "bands": layout_bands })).await;
                    let _ = api::call("update_eq_preamp", json!({ "gain": preamp })).await;
                    let _ = api::call("update_eq_effects", fx).await;
                }
                Err(e) => err = Some(e),
            }
            let running = api::call("get_eq_engine_status", json!({}))
                .await
                .ok()
                .and_then(|v| v.get("running").and_then(|x| x.as_bool()))
                .unwrap_or(false);
            JobMsg::DeviceSwitched { running, err }
        });
    } else {
        st.starting_engine = true;
        spawn_job(st, async move {
            let args = if device_name.trim().is_empty() { json!({}) } else { json!({ "deviceName": device_name }) };
            match api::call("start_eq_engine", args).await {
                Ok(msg) => {
                    let _ = api::call("update_eq_bands", json!({ "bands": layout_bands })).await;
                    let _ = api::call("update_eq_preamp", json!({ "gain": preamp })).await;
                    let _ = api::call("update_eq_effects", fx).await;
                    JobMsg::EngineStarted(Ok(msg.as_str().unwrap_or("").to_string()))
                }
                Err(e) => JobMsg::EngineStarted(Err(e)),
            }
        });
    }
}

fn refresh_status_job(st: &mut State) {
    spawn_job(st, async {
        let (eng, def_dev) = tokio::join!(
            api::call("get_eq_engine_status", json!({})),
            api::call("get_default_audio_device", json!({})),
        );
        let running = eng.ok().and_then(|v| v.get("running").and_then(|x| x.as_bool())).unwrap_or(false);
        let default_dev = def_dev.ok().and_then(|v| v.as_str().map(|s| s.to_string())).unwrap_or_default();
        JobMsg::StatusTick { running, default_dev }
    });
}

fn refresh_devices_job(st: &mut State) {
    spawn_job(st, async {
        let devs = api::call("list_audio_devices", json!({})).await;
        let list = devs.ok().and_then(|v| serde_json::from_value::<Vec<AudioDevice>>(v).ok()).unwrap_or_default();
        JobMsg::Devices(list)
    });
}

fn select_preset(st: &mut State, preset_id: &str) {
    let Some(preset) = st.presets.iter().find(|p| p.id == preset_id).cloned() else { return };
    let layout = layout_for_count(st.layout_count);
    let mapped = map_bands_to_layout(&preset.bands, layout);
    st.selected_preset_id = preset.id.clone();
    st.bands = mapped.clone();
    let fx = preset.effects.unwrap_or_default();
    st.fx = fx;

    api::write_setting(STORE_SELECTED, &st.selected_preset_id);
    api::write_setting(STORE_BANDS, &st.bands);
    api::write_setting(STORE_FX, &st.fx);
    api::call_bg("update_eq_effects", fx_json(&fx));

    let running = st.engine_running;
    let fitted = engine_bands_json(&mapped);
    let pid = preset.id.clone();
    let pname = preset.name.clone();
    spawn_job(st, async move {
        let res = api::call("apply_eq_preset", json!({ "presetId": pid })).await;
        if res.is_ok() && running {
            let _ = api::call("update_eq_bands", json!({ "bands": fitted })).await;
        }
        JobMsg::PresetApplied { name: pname, res: res.map(|_| ()) }
    });
}

fn select_custom_preset(st: &mut State) {
    let saved_custom = api::read_setting::<Vec<Band>>(STORE_CUSTOM_BANDS);
    let custom_bands: Vec<Band> = match saved_custom {
        Some(list) if list.len() == st.bands.len() => st
            .bands
            .iter()
            .enumerate()
            .map(|(i, b)| Band { freq: b.freq, gain: list.get(i).map(|x| x.gain).unwrap_or(0.0) })
            .collect(),
        _ => st.bands.iter().map(|b| Band { freq: b.freq, gain: 0.0 }).collect(),
    };
    st.bands = custom_bands;
    if let Some(saved_fx) = api::read_setting::<EqEffects>(STORE_FX) {
        st.fx = saved_fx;
        api::call_bg("update_eq_effects", fx_json(&saved_fx));
    }
    st.selected_preset_id = CUSTOM_PRESET_ID.to_string();
    api::write_setting(STORE_SELECTED, &CUSTOM_PRESET_ID);
    api::call_bg("update_eq_bands", json!({ "bands": engine_bands_json(&st.bands) }));
}

fn submit_save_preset(s: &mut AppState, _tx: &mut Tx) {
    let st = &mut s.pages.audio_eq;
    let name = st.preset_name.text.trim().to_string();
    if name.is_empty() {
        s.toast("error", format!("{}: {}", tr("audioEq.saveFailed", "保存失败"), "请输入预设名称"));
        return;
    }
    if st.importing {
        return;
    }
    let content = build_fac_content(&name, &st.fx, &st.bands);
    st.importing = true;
    spawn_job(st, async move {
        match api::call("import_eq_preset", json!({ "content": content })).await {
            Ok(v) => match serde_json::from_value::<EqPreset>(v) {
                Ok(p) => JobMsg::PresetSavedNew(Ok(p), name),
                Err(e) => JobMsg::PresetSavedNew(Err(e.to_string()), name),
            },
            Err(e) => JobMsg::PresetSavedNew(Err(e), name),
        }
    });
}

fn preset_name_edit(s: &mut AppState) -> &mut TextEdit {
    &mut s.pages.audio_eq.preset_name
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    static EQ_EXT_LISTEN_ONCE: std::sync::Once = std::sync::Once::new();
    EQ_EXT_LISTEN_ONCE.call_once(|| {
        s.listen("audio-eq-changed", |s: &mut AppState, p: &Value| {
            let kind = p.get("kind").and_then(Value::as_str).unwrap_or("");
            match kind {
                "engine" => {
                    let running = p.get("running").and_then(Value::as_bool);
                    let dev_name = p.get("deviceName").and_then(Value::as_str).map(|d| d.to_string());
                    let st = &mut s.pages.audio_eq;
                    if let Some(r) = running {
                        st.engine_running = r;
                    }
                    st.starting_engine = false;
                    if let Some(d) = dev_name {
                        if !d.trim().is_empty() && !st.device_switching {
                            st.selected_device = d.clone();
                            api::write_setting(STORE_DEVICE, &d);
                        }
                    }
                }
                "bands" => {
                    let raw = p.get("bands").cloned().unwrap_or(Value::Null);
                    let pairs = serde_json::from_value::<Vec<(f64, f64)>>(raw.clone()).ok().or_else(|| {
                        serde_json::from_value::<Vec<Band>>(raw).ok().map(|list| list.into_iter().map(|b| (b.freq, b.gain)).collect())
                    });
                    if let Some(pairs) = pairs {
                        if !pairs.is_empty() {
                            let src: Vec<Band> = pairs.into_iter().map(|(freq, gain)| Band { freq, gain }).collect();
                            let st = &mut s.pages.audio_eq;
                            let layout = layout_for_count(st.layout_count);
                            st.bands = map_bands_to_layout(&src, layout);
                            api::write_setting(STORE_BANDS, &st.bands);
                        }
                    }
                }
                "preamp" => {
                    if let Some(gain) = p.get("gain").and_then(Value::as_f64) {
                        let st = &mut s.pages.audio_eq;
                        st.preamp = gain.clamp(-12.0, 12.0);
                        api::write_setting(STORE_PREAMP, &st.preamp);
                    }
                }
                "fx" => {
                    if let Some(obj) = p.get("fx").and_then(Value::as_object) {
                        let st = &mut s.pages.audio_eq;
                        let mut touched = false;
                        if let Some(v) = obj.get("clarity").and_then(Value::as_f64) {
                            st.fx.clarity = v.clamp(0.0, 1.0);
                            touched = true;
                        }
                        if let Some(v) = obj.get("ambience").and_then(Value::as_f64) {
                            st.fx.ambience = v.clamp(0.0, 1.0);
                            touched = true;
                        }
                        if let Some(v) = obj.get("width").and_then(Value::as_f64) {
                            st.fx.width = v.clamp(0.0, 1.0);
                            touched = true;
                        }
                        if let Some(v) = obj.get("dynamics").and_then(Value::as_f64) {
                            st.fx.dynamics = v.clamp(0.0, 1.0);
                            touched = true;
                        }
                        if let Some(v) = obj.get("bass").and_then(Value::as_f64) {
                            st.fx.bass = v.clamp(0.0, 1.0);
                            touched = true;
                        }
                        if touched {
                            api::write_setting(STORE_FX, &st.fx);
                        }
                    }
                }
                "preset" => {
                    if let Some(id) = p.get("presetId").and_then(Value::as_str) {
                        if !id.is_empty() {
                            let st = &mut s.pages.audio_eq;
                            st.eq_pending_preset_id = Some(id.to_string());
                            st.eq_presets_refresh_pending = true;
                        }
                    }
                }
                "driver" => {
                    s.pages.audio_eq.eq_driver_refresh_pending = true;
                }
                "presetImported" | "presetListDirty" => {
                    s.pages.audio_eq.eq_presets_refresh_pending = true;
                }
                "presetDeleted" => {
                    let del_id = p.get("presetId").and_then(Value::as_str).map(|id| id.to_string());
                    let st = &mut s.pages.audio_eq;
                    st.eq_presets_refresh_pending = true;
                    if let Some(id) = del_id {
                        if st.selected_preset_id == id {
                            st.selected_preset_id.clear();
                            api::write_setting(STORE_SELECTED, &st.selected_preset_id);
                        }
                    }
                }
                _ => {}
            }
        });
    });

    let mut changed = false;
    if !s.pages.audio_eq.inited {
        s.pages.audio_eq.inited = true;
        s.pages.audio_eq.loading = true;
        start_load_all(&mut s.pages.audio_eq);
        s.pages.audio_eq.last_status_poll = now;
        changed = true;
    }

    // Drain background job results first (avoid holding receiver borrow across AppState mutations).
    let mut msgs: Vec<JobMsg> = Vec::new();
    {
        let st = &mut s.pages.audio_eq;
        if let Some(rx) = st.job_rx.as_mut() {
            while let Ok(m) = rx.try_recv() {
                msgs.push(m);
            }
        }
    }
    for msg in msgs {
        changed = true;
        match msg {
            JobMsg::Loaded { driver, engine_running, presets, devices, default_dev } => {
                apply_loaded(&mut s.pages.audio_eq, driver, engine_running, presets, devices, default_dev);
            }
            JobMsg::Devices(list) => {
                s.pages.audio_eq.devices = list;
            }
            JobMsg::StatusTick { running, default_dev } => {
                let st = &mut s.pages.audio_eq;
                st.engine_running = running;
                if !default_dev.trim().is_empty() && !is_fxsound(&default_dev) {
                    let prev = st.last_default_device.clone();
                    let changed_default = !prev.trim().is_empty() && !is_fxsound(&prev) && prev != default_dev;
                    if changed_default && !st.device_switching {
                        if st.engine_running {
                            start_engine_chain(st, default_dev.clone(), true);
                        } else {
                            st.selected_device = default_dev.clone();
                            refresh_devices_job(st);
                        }
                    }
                    st.last_default_device = default_dev;
                }
            }
            JobMsg::InstallResult { uninstall, res } => {
                let st = &mut s.pages.audio_eq;
                st.installing = false;
                st.uninstalling = false;
                match res {
                    Ok(desc) => {
                        let title = if uninstall { t("audioEq.uninstallSuccess") } else { t("audioEq.installSuccess") };
                        s.toast("success", if desc.is_empty() { title } else { format!("{title}: {desc}") });
                        start_load_all(&mut s.pages.audio_eq);
                    }
                    Err(e) => {
                        let title = if uninstall { t("audioEq.uninstallFailed") } else { t("audioEq.installFailed") };
                        s.toast("error", format!("{title}: {e}"));
                    }
                }
            }
            JobMsg::EngineStarted(res) => {
                s.pages.audio_eq.starting_engine = false;
                match res {
                    Ok(_) => {
                        s.toast("success", t("audioEq.engineStarted"));
                        refresh_status_job(&mut s.pages.audio_eq);
                    }
                    Err(e) => {
                        s.toast("error", format!("{}: {e}", t("audioEq.engineStartFailed")));
                        refresh_status_job(&mut s.pages.audio_eq);
                    }
                }
            }
            JobMsg::EngineStopped(res) => match res {
                Ok(_) => {
                    s.pages.audio_eq.engine_running = false;
                    s.toast("info", t("audioEq.engineStopped"));
                    refresh_status_job(&mut s.pages.audio_eq);
                }
                Err(e) => s.toast("error", format!("{}: {e}", t("audioEq.engineStopFailed"))),
            },
            JobMsg::DeviceSwitched { running, err } => {
                s.pages.audio_eq.device_switching = false;
                s.pages.audio_eq.engine_running = running;
                if let Some(e) = err {
                    s.toast("error", format!("{}: {e}", t("audioEq.engineStartFailed")));
                }
                refresh_devices_job(&mut s.pages.audio_eq);
            }
            JobMsg::PresetApplied { name, res } => match res {
                Ok(_) => s.toast("success", format!("{}: {name}", t("audioEq.presetApplied"))),
                Err(e) => log::warn!("[audio_eq] apply preset failed: {e}"),
            },
            JobMsg::PresetImported(res) => {
                s.pages.audio_eq.importing = false;
                match res {
                    Ok(p) => {
                        let name = p.name.clone();
                        let pid = p.id.clone();
                        let st = &mut s.pages.audio_eq;
                        st.presets.push(p);
                        st.imported_ids.push(pid);
                        api::write_setting(STORE_IMPORTED, &st.imported_ids);
                        s.toast("success", format!("{}: {name}", t("audioEq.importSuccess")));
                    }
                    Err(e) => s.toast("error", format!("{}: {e}", t("audioEq.importFailed"))),
                }
            }
            JobMsg::PresetSavedNew(res, name) => {
                s.pages.audio_eq.importing = false;
                match res {
                    Ok(p) => {
                        let pid = p.id.clone();
                        let st = &mut s.pages.audio_eq;
                        st.presets.push(p);
                        st.saved_ids.push(pid.clone());
                        st.selected_preset_id = pid;
                        st.save_modal_open = false;
                        api::write_setting(STORE_SAVED, &st.saved_ids);
                        api::write_setting(STORE_SELECTED, &st.selected_preset_id);
                        st.preset_name.replace_text("");
                        s.toast("success", format!("{}: {name}", tr("audioEq.saveSuccess", "保存成功")));
                    }
                    Err(e) => s.toast("error", format!("{}: {e}", tr("audioEq.saveFailed", "保存失败"))),
                }
            }
            JobMsg::PresetSavedExisting(res, name) => match res {
                Ok(_) => {
                    s.toast("success", format!("{}: {name}", tr("audioEq.saveSuccess", "保存成功")));
                    start_load_all(&mut s.pages.audio_eq);
                }
                Err(e) => s.toast("error", format!("{}: {e}", tr("audioEq.saveFailed", "保存失败"))),
            },
            JobMsg::PresetExported(res, path) => match res {
                Ok(_) => s.toast("success", format!("导出成功: {path}")),
                Err(e) => s.toast("error", format!("导出失败: {e}")),
            },
            JobMsg::PresetDeleted(res, id, name) => match res {
                Ok(_) => {
                    let st = &mut s.pages.audio_eq;
                    st.presets.retain(|p| p.id != id);
                    st.saved_ids.retain(|x| x != &id);
                    st.imported_ids.retain(|x| x != &id);
                    if st.selected_preset_id == id {
                        st.selected_preset_id.clear();
                        api::write_setting(STORE_SELECTED, &st.selected_preset_id);
                    }
                    api::write_setting(STORE_SAVED, &st.saved_ids);
                    api::write_setting(STORE_IMPORTED, &st.imported_ids);
                    s.toast("info", format!("{}: {name}", t("audioEq.deleteSuccess")));
                }
                Err(e) => s.toast("error", format!("{}: {e}", t("audioEq.deleteFailed"))),
            },
        }
    }

    if s.pages.audio_eq.eq_driver_refresh_pending {
        s.pages.audio_eq.eq_driver_refresh_pending = false;
        let _ = s.take_query("eq.ext_driver");
        let _ = s.take_query("eq.ext_devices");
        api::spawn_call("eq.ext_driver", "check_virtual_audio_driver", json!({}));
        api::spawn_call("eq.ext_devices", "list_audio_devices", json!({}));
    }
    if s.pages.audio_eq.eq_presets_refresh_pending {
        s.pages.audio_eq.eq_presets_refresh_pending = false;
        let _ = s.take_query("eq.ext_presets");
        api::spawn_call("eq.ext_presets", "get_eq_presets", json!({}));
    }
    if let Some(res) = s.take_query("eq.ext_driver") {
        if let Ok(v) = res {
            if let Ok(d) = serde_json::from_value::<DriverStatus>(v) {
                s.pages.audio_eq.driver = Some(d);
                changed = true;
            }
        }
    }
    if let Some(res) = s.take_query("eq.ext_devices") {
        if let Ok(v) = res {
            if let Ok(list) = serde_json::from_value::<Vec<AudioDevice>>(v) {
                s.pages.audio_eq.devices = list;
                changed = true;
            }
        }
    }
    if let Some(res) = s.take_query("eq.ext_presets") {
        match res {
            Ok(v) => {
                if let Ok(list) = serde_json::from_value::<Vec<EqPreset>>(v) {
                    s.pages.audio_eq.presets = list;
                }
                let st = &mut s.pages.audio_eq;
                if let Some(id) = st.eq_pending_preset_id.take() {
                    if let Some(preset) = st.presets.iter().find(|p| p.id == id).cloned() {
                        let layout = layout_for_count(st.layout_count);
                        st.bands = map_bands_to_layout(&preset.bands, layout);
                        st.selected_preset_id = preset.id.clone();
                        save_bands_store(st);
                    }
                }
                if !st.selected_preset_id.is_empty()
                    && st.selected_preset_id != CUSTOM_PRESET_ID
                    && !st.presets.iter().any(|p| p.id == st.selected_preset_id)
                {
                    st.selected_preset_id.clear();
                    api::write_setting(STORE_SELECTED, &st.selected_preset_id);
                }
                changed = true;
            }
            Err(_) => {
                s.pages.audio_eq.eq_pending_preset_id = None;
            }
        }
    }

    // 50 ms throttled engine band sync (local drag preview updates immediately).
    {
        let st = &mut s.pages.audio_eq;
        if st.engine_sync_now {
            if st.engine_running {
                let fitted = engine_bands_json(&st.bands);
                api::call_bg("update_eq_bands", json!({ "bands": fitted }));
                st.last_engine_sync = now;
            }
            st.engine_sync_now = false;
            st.engine_sync_dirty = false;
        } else if st.engine_sync_dirty {
            if st.engine_running && now - st.last_engine_sync >= 0.05 {
                let fitted = engine_bands_json(&st.bands);
                api::call_bg("update_eq_bands", json!({ "bands": fitted }));
                st.last_engine_sync = now;
                st.engine_sync_dirty = false;
            } else if !st.engine_running {
                st.engine_sync_dirty = false;
            }
        }
    }

    // Periodic engine + default playback device check every 3s.
    if now - s.pages.audio_eq.last_status_poll >= 3.0 {
        s.pages.audio_eq.last_status_poll = now;
        if !s.pages.audio_eq.device_switching {
            refresh_status_job(&mut s.pages.audio_eq);
        }
    }

    let busy = s.pages.audio_eq.loading
        || s.pages.audio_eq.installing
        || s.pages.audio_eq.uninstalling
        || s.pages.audio_eq.starting_engine
        || s.pages.audio_eq.importing;
    if busy {
        s.pages.audio_eq.spin_angle = (s.pages.audio_eq.spin_angle + 0.35) % (2.0 * PI);
        tx.wake_after(std::time::Duration::from_millis(50));
        changed = true;
    }
    changed
}

pub fn view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    let st = &s.pages.audio_eq;
    let pal = s.pal();
    let accent = pal.accent;
    let label_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x2D3748) };
    let desc_color = if pal.dark { hex(0xFFFFFF) } else { hex(0x718096) };
    let heading_color = pal.text;

    let mut root = col().w_full().pt(32.0).gap(24.0).child(widgets::page_header_mb(&t("audioEq.title"), None, true, 24.0, s));

    if st.loading {
        let spinner_box = col()
            .w_full()
            .min_h(400.0)
            .center()
            .gap(12.0)
            .child(ui::spinner(28.0, accent, st.spin_angle))
            .child(text(t("audioEq.loading")).font(ts(14.0, 400.0)).color(desc_color));
        root = root.child(spinner_box);
        return root;
    }

    // ===== Top driver card =====
    let driver_installed = st.driver.as_ref().map(|d| d.installed).unwrap_or(false);
    let needs_reboot = st.driver.as_ref().map(|d| d.needs_reboot).unwrap_or(false);
    let device_name_text = st
        .driver
        .as_ref()
        .filter(|d| !d.device_name.is_empty())
        .map(|d| d.device_name.clone())
        .unwrap_or_else(|| t("audioEq.virtualSoundCardDesc"));

    let icon_box = row()
        .size(40.0, 40.0)
        .radius(10.0)
        .continuous_corners()
        .center()
        .fill(accent.alpha(0.12))
        .child(ic("Volume2", 20.0, accent));

    let title_v = col()
        .items_start()
        .gap(2.0)
        .child(text(format!("{} & {}", t("audioEq.virtualSoundCard"), t("audioEq.eqEngine"))).font(ts(16.0, 700.0)).color(heading_color))
        .child(text(device_name_text).font(ts(12.0, 400.0)).color(desc_color));

    let mut badges_row = row().items_center().gap(8.0);
    if st.engine_running {
        badges_row = badges_row.child(ui::controls::badge_pill(
            t("audioEq.running"),
            if pal.dark { rgba(56, 161, 105, 0.22) } else { hex(0xE6FFFA) },
            if pal.dark { hex(0x68D391) } else { hex(0x2F855A) },
        ));
    }
    if needs_reboot {
        badges_row = badges_row.child(ui::controls::badge_pill(
            t("audioEq.needsReboot"),
            if pal.dark { rgba(221, 107, 32, 0.22) } else { hex(0xFFFAF0) },
            if pal.dark { hex(0xF6AD55) } else { hex(0xC05621) },
        ));
    } else if driver_installed {
        badges_row = badges_row.child(ui::controls::badge_pill(
            t("audioEq.installed"),
            if pal.dark { rgba(56, 161, 105, 0.22) } else { hex(0xF0FFF4) },
            if pal.dark { hex(0x68D391) } else { hex(0x38A169) },
        ));
    } else {
        badges_row = badges_row.child(ui::controls::badge_pill(
            t("audioEq.notInstalled"),
            if pal.dark { rgba(255, 255, 255, 0.1) } else { hex(0xEDF2F7) },
            desc_color,
        ));
    }

    let header_row = row()
        .w_full()
        .items_center()
        .justify_between()
        .flex_wrap()
        .gap(12.0)
        .child(row().items_center().gap(12.0).child(icon_box).child(title_v))
        .child(badges_row);

    let mut left_actions = row().items_center().gap(8.0);
    if driver_installed && !needs_reboot {
        left_actions = left_actions.child(
            ui::Button::new(t("audioEq.uninstallDriver"))
                .icon(ic("Trash2", 16.0, pal.red))
                .variant(BtnVariant::Ghost)
                .size(BtnSize::Sm)
                .disabled(st.uninstalling)
                .build(s, |s: &mut AppState, _tx: &mut Tx| {
                    let st = &mut s.pages.audio_eq;
                    if st.uninstalling {
                        return;
                    }
                    st.uninstalling = true;
                    spawn_job(st, async {
                        let res = api::call("uninstall_virtual_audio_driver", json!({})).await.map(|v| v.as_str().unwrap_or("").to_string());
                        JobMsg::InstallResult { uninstall: true, res }
                    });
                }),
        );
    }

    let mut right_actions = row().items_center().gap(8.0);
    if !driver_installed && !needs_reboot {
        right_actions = right_actions.child(
            ui::Button::new(if st.installing { t("audioEq.installing") } else { t("audioEq.installDriver") })
                .icon(if st.installing { ui::spinner(14.0, Color::WHITE, st.spin_angle) } else { ic("Download", 16.0, Color::WHITE) })
                .variant(BtnVariant::Accent)
                .size(BtnSize::Sm)
                .disabled(st.installing)
                .build(s, |s: &mut AppState, _tx: &mut Tx| {
                    let st = &mut s.pages.audio_eq;
                    if st.installing {
                        return;
                    }
                    st.installing = true;
                    spawn_job(st, async {
                        let res = api::call("install_virtual_audio_driver", json!({})).await.map(|v| v.as_str().unwrap_or("").to_string());
                        JobMsg::InstallResult { uninstall: false, res }
                    });
                }),
        );
    }
    if !st.engine_running {
        right_actions = right_actions.child(
            row()
                .h(32.0)
                .px(12.0)
                .radius(999.0)
                .items_center()
                .justify_center()
                .gap(6.0)
                .fill(hex(0x38A169))
                .hover(hex(0x2F855A))
                .disabled(!driver_installed || st.starting_engine)
                .opacity(if !driver_installed || st.starting_engine { 0.4 } else { 1.0 })
                .on_press(|s: &mut AppState, _tx: &mut Tx| {
                    let st = &mut s.pages.audio_eq;
                    if st.starting_engine || st.device_switching {
                        return;
                    }
                    let dev = st.selected_device.clone();
                    start_engine_chain(st, dev, false);
                })
                .child(ic("Play", 16.0, Color::WHITE))
                .child(
                    text(if st.starting_engine { t("audioEq.starting") } else { t("audioEq.startEngine") })
                        .font(ts(14.0, 500.0))
                        .color(Color::WHITE),
                ),
        );
    } else {
        let stop_bg = if s.glass_on { Color::TRANSPARENT } else { pal.solidify_btn_bg(Color::TRANSPARENT) };
        let stop_hover = if s.glass_on { pal.red_bg } else { pal.solidify_btn_hover(stop_bg, pal.red_bg) };
        right_actions = right_actions.child(
            row()
                .h(32.0)
                .px(12.0)
                .radius(999.0)
                .items_center()
                .justify_center()
                .gap(6.0)
                .border(1.0, pal.red)
                .fill(stop_bg)
                .hover(stop_hover)
                .on_press(|s: &mut AppState, _tx: &mut Tx| {
                    s.pages.audio_eq.engine_running = false;
                    spawn_job(&mut s.pages.audio_eq, async {
                        let res = api::call("stop_eq_engine", json!({})).await.map(|_| ());
                        JobMsg::EngineStopped(res)
                    });
                })
                .child(ic("X", 15.0, pal.red))
                .child(text(t("audioEq.stopEngine")).font(ts(14.0, 500.0)).color(pal.red)),
        );
    }
    right_actions = right_actions.child(ui::icon_btn(ic("RefreshCw", 16.0, pal.text_secondary), s, |s: &mut AppState, _tx: &mut Tx| {
        start_load_all(&mut s.pages.audio_eq);
    }));

    let mut driver_col = col().w_full().padding(16.0).gap(12.0).child(header_row).child(
        row().w_full().justify_between().flex_wrap().gap(8.0).child(left_actions).child(right_actions),
    );

    if !driver_installed {
        driver_col = driver_col.child(text(t("audioEq.installDriverFirst")).font(ts(12.0, 400.0)).color(hex(0xED8936)));
    }
    root = root.child(widgets::liquid_glass_card(driver_col, s, GlassCardOpts::default().radius(R_3XL)));

    // ===== Audio device + preamp card =====
    let dev_options: Vec<SelectOption> = st.devices.iter().map(|d| SelectOption::new(d.name.clone(), d.name.clone())).collect();
    let device_select = ui::custom_select("eq-device-select", &st.selected_device, &dev_options, 0.0, s, |s: &mut AppState, val: String, _tx: &mut Tx| {
        let st = &mut s.pages.audio_eq;
        if st.device_switching {
            return;
        }
        st.selected_device = val.clone();
        api::write_setting(STORE_DEVICE, &val);
        if st.engine_running {
            start_engine_chain(st, val, true);
        } else {
            refresh_devices_job(st);
        }
    });

    let preamp_text = format!("{}{:.1} dB", if st.preamp > 0.0 { "+" } else { "" }, st.preamp)
        .replace(".0 dB", " dB");
    let preamp_color = if st.preamp == 0.0 { desc_color } else if st.preamp > 0.0 { hex(0x38A169) } else { hex(0xE53E3E) };

    let device_card = col().w_full().padding(16.0).child(
        row().w_full().items_center().flex_wrap().gap(16.0)
            .child(
                row().min_w(260.0).max_w(380.0).items_center().gap(8.0)
                    .child(text("音频设备").font(ts(14.0, 700.0)).color(heading_color))
                    .child(col().grow(1.0).min_w(0.0).child(device_select))
                    .child(ui::icon_btn(ic("RefreshCw", 14.0, pal.text_secondary), s, |s: &mut AppState, _tx: &mut Tx| {
                        refresh_devices_job(&mut s.pages.audio_eq);
                    })),
            )
            .child(text("总增益").font(ts(14.0, 700.0)).color(heading_color).ml(8.0))
            .child(
                col().grow(1.0).min_w(120.0).child(ui::slider_step("eq-preamp", st.preamp as f32, -12.0, 12.0, 0.5, s, |s: &mut AppState, v: f32, _tx: &mut Tx| {
                    let st = &mut s.pages.audio_eq;
                    st.preamp = v as f64;
                    api::write_setting(STORE_PREAMP, &st.preamp);
                    api::call_bg("update_eq_preamp", json!({ "gain": st.preamp }));
                })),
            )
            .child(text(preamp_text).font(ts(14.0, 700.0)).color(preamp_color).min_w(64.0)),
    );
    root = root.child(widgets::liquid_glass_card(device_card, s, GlassCardOpts::default().radius(R_3XL)));

    // ===== Left: EQ + FX, Right: presets =====
    let layout = layout_for_count(st.layout_count);
    let mut switcher = row().padding(2.0).radius(999.0).fill(if pal.dark { hex(0x2A2A2A) } else { hex(0xEDF2F7) }).items_center();
    for l in BAND_LAYOUTS {
        let active = l.count == st.layout_count;
        let count = l.count;
        switcher = switcher.child(
            row()
                .px(8.0)
                .py(2.0)
                .radius(999.0)
                .fill(if active { accent } else { Color::TRANSPARENT })
                .hover(if active { accent } else { pal.hover })
                .center()
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    let st = &mut s.pages.audio_eq;
                    if st.layout_count == count {
                        return;
                    }
                    let ld = layout_for_count(count);
                    let mapped = map_bands_to_layout(&st.bands, ld);
                    st.layout_count = count;
                    st.bands = mapped;
                    api::write_setting(STORE_LAYOUT, &count);
                    save_bands_store(&st);
                    if st.engine_running {
                        st.engine_sync_now = true;
                    }
                })
                .child(text(format!("{count}")).font(ts(12.0, if active { 700.0 } else { 500.0 })).color(if active { Color::WHITE } else { desc_color })),
        );
    }

    let eq_header = row()
        .w_full()
        .items_center()
        .justify_between()
        .child(text(t("audioEq.equalizer")).font(ts(16.0, 700.0)).color(heading_color))
        .child(
            row().items_center().gap(8.0).child(switcher).child(
                ui::Button::new(t("audioEq.reset"))
                    .icon(ic("RefreshCw", 14.0, pal.text_secondary))
                    .variant(BtnVariant::Ghost)
                    .size(BtnSize::Xs)
                    .radius(999.0)
                    .build(s, |s: &mut AppState, _tx: &mut Tx| {
                        let st = &mut s.pages.audio_eq;
                        for b in &mut st.bands {
                            b.gain = 0.0;
                        }
                        save_bands_store(&st);
                        if st.engine_running {
                            st.engine_sync_now = true;
                        }
                    }),
            ),
        );

    let compact = layout.count > 16;
    let mut sliders_row = row().w_full().px(4.0).items_stretch().justify_between();
    if compact {
        sliders_row = sliders_row.gap(2.0);
    } else {
        sliders_row = sliders_row.gap(4.0);
    }
    for (i, b) in st.bands.iter().enumerate() {
        let lbl = layout.range_labels.and_then(|ls| ls.get(i)).map(|s| s.to_string()).unwrap_or_else(|| format_freq(b.freq));
        sliders_row = sliders_row.child(sliders::band_slider(i, b.gain, lbl, compact, s));
    }

    // Stack curve canvas and band sliders in one grid cell.
    let curve_stack = el()
        .w_full()
        .grid_columns(&[GridTrack::new(0.0, 1.0)])
        .child(sliders::freq_response_curve(&st.bands, s).grid_place(0, 1, 0, 1))
        .child(sliders_row.grid_place(0, 1, 0, 1));

    let mut eq_col = col().w_full().padding(16.0).gap(16.0).child(eq_header).child(curve_stack);
    if let Some(ranges) = layout.ranges {
        let mut knobs_row = row().w_full().px(4.0).items_center().justify_between().gap(4.0);
        for (i, b) in st.bands.iter().enumerate() {
            let (min_f, max_f) = ranges.get(i).copied().unwrap_or((b.freq * 0.7, b.freq * 1.4));
            knobs_row = knobs_row.child(col().grow(1.0).items_center().child(sliders::freq_knob(i, b.freq, min_f, max_f, s)));
        }
        eq_col = eq_col.child(knobs_row);
    }
    let eq_card = widgets::liquid_glass_card(eq_col, s, GlassCardOpts::default().radius(R_3XL));

    let fx_specs: [(&str, &str, &str, f64); 5] = [
        ("clarity", "清晰度", "提升声音清晰度", st.fx.clarity),
        ("ambience", "环境", "模拟空间混响", st.fx.ambience),
        ("width", "环绕", "拓宽声场", st.fx.width),
        ("dynamics", "动态", "提升响度", st.fx.dynamics),
        ("bass", "低音", "增强低频谐波", st.fx.bass),
    ];
    let mut fx_list = col().w_full().gap(12.0);
    for (key, label, desc, val) in fx_specs.iter() {
        let display_val = (val * 10.0).round() as i32;
        let row_label = row()
            .w_full()
            .items_center()
            .justify_between()
            .child(
                row().items_center().gap(8.0)
                    .child(text(*label).font(ts(14.0, 500.0)).color(label_color))
                    .child(text(*desc).font(ts(12.0, 400.0)).color(desc_color)),
            )
            .child(text(format!("{display_val}")).font(ts(14.0, 700.0)).color(if *val > 0.0 { accent } else { desc_color }).min_w(28.0));

        let slider_key = format!("eq-fx-{key}");
        let fkey = key.to_string();
        fx_list = fx_list.child(
            col().w_full().gap(4.0).child(row_label).child(
                ui::slider_step(&slider_key, (val * 10.0).round() as f32, 0.0, 10.0, 1.0, s, move |s: &mut AppState, v: f32, _tx: &mut Tx| {
                    let st = &mut s.pages.audio_eq;
                    let fv: f64 = (v.round() as f64 / 10.0).clamp(0.0, 1.0);
                    match fkey.as_str() {
                        "clarity" => st.fx.clarity = fv,
                        "ambience" => st.fx.ambience = fv,
                        "width" => st.fx.width = fv,
                        "dynamics" => st.fx.dynamics = fv,
                        "bass" => st.fx.bass = fv,
                        _ => {}
                    }
                    api::call_bg("update_eq_effects", fx_json(&st.fx));
                    api::write_setting(STORE_FX, &st.fx);
                    api::write_setting(STORE_SELECTED, &st.selected_preset_id);
                }),
            ),
        );
    }
    let fx_card = widgets::liquid_glass_card(
        col().w_full().padding(16.0).gap(12.0)
            .child(text("音效处理").font(ts(16.0, 700.0)).color(heading_color))
            .child(fx_list),
        s,
        GlassCardOpts::default().radius(R_3XL),
    );

    let left_col = col().w_full().min_w(0.0).grid_place(0, 1, 0, 1).gap(16.0).child(eq_card).child(fx_card);

    // Right preset card
    let preset_labels = [t("audioEq.presets"), tr("audioEq.import", "导入")];
    let preset_labels_ref: Vec<&str> = preset_labels.iter().map(|s| s.as_str()).collect();
    let tab_bar = ui::island_tab_bar("eq-preset-tabs", &preset_labels_ref, st.tab_index, s, cx, |s: &mut AppState, idx: usize, _tx: &mut Tx| {
        s.pages.audio_eq.tab_index = idx;
    }).w_fit().max_w_full();

    let icon_color_idle = if pal.dark { hex(0xAAAAAA) } else { hex(0x4A5568) };
    let border_idle = accent.alpha(24.0 / 255.0);

    let preset_row = |preset: &EqPreset, small: bool, deletable: bool, _s: &AppState| -> El {
        let is_sel = st.selected_preset_id == preset.id;
        let ic_name = preset_icon_name(&preset.name);
        let mut preset_bg = if is_sel { accent.alpha(0.07) } else { accent.alpha(0.016) };
        let mut preset_hover = if is_sel { accent.alpha(0.07) } else { accent.alpha(0.06) };
        if !s.glass_on {
            preset_bg = pal.solidify_btn_bg(preset_bg);
            preset_hover = pal.solidify_btn_hover(preset_bg, preset_hover);
        }
        let main_row = row()
            .grow(1.0)
            .min_w(0.0)
            .px(12.0)
            .py(if small { 8.0 } else { 10.0 })
            .radius(R_LG)
            .continuous_corners()
            .items_center()
            .gap(8.0)
            .border(1.0, if is_sel { accent } else { border_idle })
            .fill(preset_bg)
            .hover(preset_hover)
            .on_press({
                let pid = preset.id.clone();
                move |s: &mut AppState, _tx: &mut Tx| {
                    select_preset(&mut s.pages.audio_eq, &pid);
                }
            })
            .child(ic(ic_name, if small { 14.0 } else { 16.0 }, if is_sel { accent } else { icon_color_idle }))
            .child(
                text(preset.name.clone())
                    .font(ts(if small { 12.0 } else { 14.0 }, if is_sel { 700.0 } else { 500.0 }))
                    .color(if is_sel { accent } else { label_color })
                    .truncate()
                    .min_w(0.0)
                    .grow(1.0),
            );

        if deletable {
            let pid = preset.id.clone();
            let pname = preset.name.clone();
            row()
                .w_full()
                .items_center()
                .child(main_row)
                .child(
                    row()
                        .size(28.0, 28.0)
                        .ml(4.0)
                        .radius(999.0)
                        .center()
                        .fill(if s.glass_on { Color::TRANSPARENT } else { pal.solid_btn_bg() })
                        .hover(if s.glass_on { pal.hover } else { pal.solid_btn_hover() })
                        .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                            s.pages.audio_eq.delete_target = Some((pid.clone(), pname.clone()));
                        })
                        .child(ic("Trash2", 12.0, desc_color)),
                )
        } else {
            row().w_full().child(main_row)
        }
    };

    let panel: El;
    if st.tab_index == 0 {
        let mut list = col().w_full().gap(4.0);
        for p in st.presets.iter().filter(|p| !st.imported_ids.contains(&p.id) && !st.saved_ids.contains(&p.id)) {
            list = list.child(preset_row(p, false, false, s));
        }
        for p in st.presets.iter().filter(|p| st.saved_ids.contains(&p.id)) {
            list = list.child(preset_row(p, true, true, s));
        }
        let custom_sel = st.selected_preset_id == CUSTOM_PRESET_ID;
        let mut custom_bg = if custom_sel { accent.alpha(0.07) } else { accent.alpha(0.016) };
        let mut custom_hover = accent.alpha(0.06);
        if !s.glass_on {
            custom_bg = pal.solidify_btn_bg(custom_bg);
            custom_hover = pal.solidify_btn_hover(custom_bg, custom_hover);
        }
        list = list.child(
            row()
                .w_full()
                .px(12.0)
                .py(10.0)
                .radius(R_LG)
                .continuous_corners()
                .items_center()
                .gap(8.0)
                .border(1.0, if custom_sel { accent } else { border_idle })
                .fill(custom_bg)
                .hover(custom_hover)
                .on_press(|s: &mut AppState, _tx: &mut Tx| {
                    select_custom_preset(&mut s.pages.audio_eq);
                })
                .child(ic("Music", 16.0, if custom_sel { accent } else { icon_color_idle }))
                .child(text("自定义").font(ts(14.0, if custom_sel { 700.0 } else { 500.0 })).color(if custom_sel { accent } else { label_color })),
        );
        panel = col().w_full().h(430.0).child(ui::scroll_col("eq-preset-list", list));
    } else {
        let imported: Vec<&EqPreset> = st.presets.iter().filter(|p| st.imported_ids.contains(&p.id)).collect();
        let imp_bg = if s.glass_on { Color::TRANSPARENT } else { pal.solid_accent_tint(0.14) };
        let imp_hover = if s.glass_on { accent.alpha(0.06) } else { pal.solid_accent_tint(0.22) };
        let mut imp_list = col().w_full().gap(8.0).pt(8.0)
            .child(
                row()
                    .w_full()
                    .h(32.0)
                    .px(12.0)
                    .radius(999.0)
                    .items_center()
                    .justify_center()
                    .gap(6.0)
                    .fill(imp_bg)
                    .border(1.0, accent.alpha(0.25))
                    .hover(imp_hover)
                    .disabled(st.importing)
                    .on_press(|s: &mut AppState, _tx: &mut Tx| {
                        let picked = rfd::FileDialog::new().add_filter("FAC", &["fac"]).pick_file();
                        if let Some(path) = picked {
                            let st = &mut s.pages.audio_eq;
                            st.importing = true;
                            spawn_job(st, async move {
                                let res = async {
                                    let content = std::fs::read_to_string(&path).map_err(|e| e.to_string())?;
                                    let v = api::call("import_eq_preset", json!({ "content": content })).await.map_err(|e| e.to_string())?;
                                    serde_json::from_value::<EqPreset>(v).map_err(|e| e.to_string())
                                }.await;
                                JobMsg::PresetImported(res)
                            });
                        }
                    })
                    .child(ic("Upload", 14.0, accent))
                    .child(text(t("audioEq.chooseFacFile")).font(ts(14.0, 500.0)).color(accent)),
            )
            .child(text(tr("audioEq.importDesc", "导入 .fac 预设文件。")).font(ts(12.0, 400.0)).color(desc_color).wrap());


        if imported.is_empty() {
            imp_list = imp_list.child(text(t("audioEq.noImported")).font(ts(12.0, 400.0)).color(desc_color).center_y().py(8.0).w_full().justify_center());
        } else {
            let mut rows_col = col().w_full().gap(4.0);
            for p in imported {
                rows_col = rows_col.child(preset_row(p, true, true, s));
            }
            imp_list = imp_list.child(rows_col);
        }
        panel = col().w_full().h(430.0).child(ui::scroll_col("eq-import-list", imp_list));
    }

    let tab_bar_row = rune::row().w_full().justify_center().child(tab_bar);
    let mut preset_col = col().w_full().padding(16.0).gap(12.0).h_full().child(tab_bar_row).child(panel);
    if !st.selected_preset_id.is_empty() {
        let sel_id = st.selected_preset_id.clone();
        let is_imported = st.imported_ids.contains(&sel_id);
        let mut actions_col = col().w_full().gap(8.0).mt(4.0);
        if is_imported {
            let sid = sel_id.clone();
            let sname = st.presets.iter().find(|p| p.id == sid).map(|p| p.name.clone()).unwrap_or_default();
            actions_col = actions_col.child(
                ui::Button::new("保存更改")
                    .icon(ic("Save", 14.0, Color::WHITE))
                    .variant(BtnVariant::Accent)
                    .size(BtnSize::Sm)
                    .w_full(true)
                    .build(s, move |s: &mut AppState, _tx: &mut Tx| {
                        let st = &mut s.pages.audio_eq;
                        let content = build_fac_content(&sname, &st.fx, &st.bands);
                        let pid = sid.clone();
                        let pname = sname.clone();
                        spawn_job(st, async move {
                            let res = api::call("save_eq_preset", json!({ "presetId": pid, "content": content })).await.map(|_| ());
                            JobMsg::PresetSavedExisting(res, pname)
                        });
                    }),
            );
        } else {
            actions_col = actions_col.child(
                ui::Button::new("保存为预设")
                    .icon(ic("Save", 14.0, Color::WHITE))
                    .variant(BtnVariant::Accent)
                    .size(BtnSize::Sm)
                    .w_full(true)
                    .build(s, |s: &mut AppState, _tx: &mut Tx| {
                        s.pages.audio_eq.preset_name.replace_text("");
                        s.pages.audio_eq.save_modal_open = true;
                    }),
            );
        }
        let export_content = build_fac_content("新境盒-EQ调音", &st.fx, &st.bands);
        let exp_bg = if s.glass_on { Color::TRANSPARENT } else { pal.solid_accent_tint(0.14) };
        let exp_hover = if s.glass_on { accent.alpha(0.06) } else { pal.solid_accent_tint(0.22) };
        actions_col = actions_col.child(
            row()
                .w_full()
                .h(32.0)
                .px(12.0)
                .radius(999.0)
                .items_center()
                .justify_center()
                .gap(6.0)
                .fill(exp_bg)
                .border(1.0, accent.alpha(0.25))
                .hover(exp_hover)
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    let content = export_content.clone();
                    let picked = rfd::FileDialog::new()
                        .add_filter("FxSound 预设", &["fac"])
                        .set_file_name("新境盒-EQ调音.fac")
                        .save_file();
                    if let Some(path) = picked {
                        let pstr = path.to_string_lossy().to_string();
                        spawn_job(&mut s.pages.audio_eq, async move {
                            let res = api::call("export_fac_file", json!({ "path": pstr, "content": content })).await.map(|_| ());
                            JobMsg::PresetExported(res, path.to_string_lossy().to_string())
                        });
                    }
                })
                .child(ic("Download", 14.0, accent))
                .child(text("导出 .fac").font(ts(14.0, 500.0)).color(accent)),
        );
        preset_col = preset_col.child(actions_col);
    }

    let right_col = col().w(230.0).items_stretch().grid_place(1, 1, 0, 1).child(
        widgets::liquid_glass_card(preset_col, s, GlassCardOpts::default().radius(R_3XL)).h_full(),
    );

    let main_grid = el()
        .w_full()
        .grid_columns(&[GridTrack::new(0.0, 1.0), GridTrack::fixed(230.0)])
        .gap(16.0)
        .items_stretch()
        .child(left_col)
        .child(right_col);
    root = root.child(main_grid);

    // ===== Usage guide card =====
    let mut guide_col = col().w_full().padding(16.0).items_start().gap(12.0)
        .child(text(t("audioEq.usageGuide")).font(ts(14.0, 700.0)).color(heading_color));
    for (i, key) in ["audioEq.step1", "audioEq.step2", "audioEq.step3", "audioEq.step4"].iter().enumerate() {
        guide_col = guide_col.child(
            row().w_full().items_start().gap(8.0)
                .child(text(format!("{}.", i + 1)).font(ts(12.0, 700.0)).color(accent))
                .child(text(t(key)).font(ts_lh(12.0, 400.0, 1.6)).color(desc_color).wrap().grow(1.0)),
        );
    }
    root = root.child(widgets::liquid_glass_card(guide_col, s, GlassCardOpts::default().radius(R_3XL)));

    // Modals
    if st.save_modal_open {
        root = root.child(save_preset_modal(s, cx));
    }
    if let Some((del_id, del_name)) = &st.delete_target {
        let msg = tr("audioEq.deleteConfirm", "确认要删除预设「{name}」吗").replace("{name}", del_name);
        let id_clone = del_id.clone();
        let name_clone = del_name.clone();
        root = root.child(ui::confirm_dialog(
            &t("audioEq.deletePreset"),
            &msg,
            "取消",
            "删除",
            true,
            s,
            move |s: &mut AppState, _tx: &mut Tx| {
                let (id, name) = (id_clone.clone(), name_clone.clone());
                s.pages.audio_eq.delete_target = None;
                spawn_job(&mut s.pages.audio_eq, async move {
                    let res = api::call("delete_eq_preset", json!({ "presetId": id })).await.map(|_| ());
                    JobMsg::PresetDeleted(res, id, name)
                });
            },
            |s: &mut AppState, _tx: &mut Tx| {
                s.pages.audio_eq.delete_target = None;
            },
        ));
    }

    root
}

fn save_preset_modal(s: &AppState, cx: &mut Cx<AppState>) -> El {
    let _ = cx;
    let pal = s.pal();
    let body = col()
        .w_full()
        .gap(12.0)
        .child(text("将当前的频段设置保存为新预设").font(ts(14.0, 400.0)).color(pal.text_secondary))
        .child(ui::input_with_submit(
            "eq-preset-name-input",
            &s.pages.audio_eq.preset_name,
            "输入预设名称",
            s,
            preset_name_edit,
            submit_save_preset,
        ));

    let footer = row()
        .w_full()
        .px(24.0)
        .pt(8.0)
        .pb(24.0)
        .justify_end()
        .gap(10.0)
        .child(
            ui::Button::new("取消")
                .variant(BtnVariant::Ghost)
                .size(BtnSize::Sm)
                .build(s, |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.audio_eq.save_modal_open = false;
                }),
        )
        .child(
            ui::Button::new("保存")
                .icon(ic("Save", 14.0, Color::WHITE))
                .variant(BtnVariant::Accent)
                .size(BtnSize::Sm)
                .build(s, |s: &mut AppState, _tx: &mut Tx| {
                    submit_save_preset(s, _tx);
                }),
        );

    let card = col()
        .w(420.0)
        .max_w_frac(0.92)
        .max_h_frac(0.88)
        .radius(R_LG)
        .continuous_corners()
        .fill(pal.solid_modal_bg())
        .transition(Transition::opacity())
        .modal_tx(true, |s: &mut AppState, _tx: &mut Tx| {
            s.pages.audio_eq.save_modal_open = false;
        })
        .raise()
        .escape_band(rune::EscapeBand::MODAL)
        .child(
            row().w_full().px(24.0).py(16.0).items_center().justify_between()
                .child(text("保存为预设").font(ts(20.0, 600.0)).color(pal.text))
                .child(
                    row().size(28.0, 28.0).radius(R_MD).center().hover(pal.hover)
                        .on_press(|s: &mut AppState, _tx: &mut Tx| {
                            s.pages.audio_eq.save_modal_open = false;
                        })
                        .child(crate::ui::controls::close_glyph(&pal)),
                ),
        )
        .child(col().w_full().px(24.0).pt(8.0).pb(8.0).child(body))
        .child(footer);

    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.6))
        .inert();
    let layer = col()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .w_full()
        .h_full()
        .center()
        .child(card);

    crate::ui::portal_modal(
        col()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .w_full()
            .h_full()
            .child(scrim)
            .child(layer),
    )
}
