//! Startup ad modal / splash ad overlay. OWNER: Home agent. Keep `startup_ad_overlay` signature unchanged.

use crate::state::AppState;
use rune::El;

pub fn startup_ad_overlay(s: &AppState) -> Option<El> {
    crate::pages::home::ads::startup_ad_overlay(s)
}

/// Trigger background fetch of ads config (`get_ads`) once per session; safe to call on startup.
pub fn ensure_ads_loaded(s: &mut AppState) {
    crate::pages::home::ads::ensure_ads_loaded(s);
}
