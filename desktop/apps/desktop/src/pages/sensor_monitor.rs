//! State for the standalone `sensor-monitor` Rune window (`src/pages/SensorMonitorPage.tsx`).
//! Not routed in the main window; the real window UI lives in `crate::views::sensor_monitor`.

use std::collections::HashSet;

use nexbox_lib::sensor::SensorReading;
use rune::{Cx, El, TextEdit, Tx};

use crate::state::AppState;

pub struct State {
    pub inited: bool,
    pub listeners_inited: bool,
    pub listener_ids: Vec<u64>,
    pub mounted: bool,
    pub sensors: Vec<SensorReading>,
    pub updated_at: String,
    pub loading: bool,
    pub error: Option<String>,
    pub search: TextEdit,
    pub sensor_type_filter: String,
    pub hardware_type_filter: String,
    pub expanded_groups: HashSet<String>,
    pub open_filter: Option<String>,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            listeners_inited: false,
            listener_ids: Vec::new(),
            mounted: false,
            sensors: Vec::new(),
            updated_at: String::new(),
            loading: true,
            error: None,
            search: TextEdit::default(),
            sensor_type_filter: "all".to_string(),
            hardware_type_filter: "all".to_string(),
            expanded_groups: HashSet::new(),
            open_filter: None,
        }
    }
}

pub fn view(s: &AppState, cx: &mut Cx<AppState>) -> El {
    crate::views::sensor_monitor::view(s, cx)
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    crate::views::sensor_monitor::poll(s, now, tx)
}
