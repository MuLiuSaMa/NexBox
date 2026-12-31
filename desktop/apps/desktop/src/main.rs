#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    nexbox_rune_ui::bootstrap::run_entry();
}
