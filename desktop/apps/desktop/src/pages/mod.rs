//! Page modules and route dispatch (owned by main session; agents edit only their own page files).

use crate::state::AppState;
pub mod advanced;
pub mod anti_cheat_optimize;
pub mod app_manager;
pub mod audio_eq;
pub mod auto_clicker;
pub mod bsod_log;
pub mod builtin_tools;
pub mod context_menu_manager;
pub mod cpu_isolation_panel;
pub mod cpu_rename;
pub mod cpu_scheduler;
pub mod crosshair;
pub mod custom;
pub mod d_l_s_s_preset;
pub mod delta_force;
pub mod delta_force_roulette;
pub mod delta_stats;
pub mod desktop_lyrics;
pub mod disk_health;
pub mod display_filter;
pub mod dotnet_completion;
pub mod download_accelerator;
pub mod dynamic_island_window;
pub mod epic_free;
pub mod game_process_optimize;
pub mod game_tunnel;
pub mod gpu_rename;
pub mod hardware;
pub mod hidden_features;
pub mod home;
pub mod memory_cleanup;
pub mod memory_limit;
pub mod minecraft;
pub mod mood;
pub mod mouse_polling;
pub mod music;
pub mod network_optimizer;
pub mod nic_aggregation;
pub mod nvidia_driver;
pub mod nvidia_driver_download;
pub mod nvidia_recording;
pub mod optimize;
pub mod other_gun_code_platforms;
pub mod overlay_panel;
pub mod peripheral_optimize;
pub mod power_management;
pub mod pso_cache;
pub mod resolution_converter;
pub mod runtime_repair;
pub mod screen_test;
pub mod sensor_monitor;
pub mod settings;
pub mod shader_cache;
pub mod speed_test;
pub mod startup_manager;
pub mod steam;
pub mod storage_clean;
pub mod streamer_directory;
pub mod streamer_profile;
pub mod system_optimizer;
pub mod time_sync;
pub mod tools;
pub mod vac_repair;
pub mod vertical_overlay;
pub mod vtx_virtualization;
pub mod website_acceleration;
pub mod windows_update;

pub fn route_view(s: &AppState, cx: &mut rune::Cx<AppState>) -> rune::El {
    match s.route.as_str() {
        "/" => home::view(s, cx),
        "/tools" => tools::view(s, cx),
        "/hardware" => hardware::view(s, cx),
        "/builtin-tools" => builtin_tools::view(s, cx),
        "/optimization" => optimize::view(s, cx),
        "/optimize" => optimize::view(s, cx),
        "/optimize/memory-cleanup" => memory_cleanup::view(s, cx),
        "/optimize/game-process-optimize" => game_process_optimize::view(s, cx),
        "/optimize/memory-limit" => memory_limit::view(s, cx),
        "/display-filter" => display_filter::view(s, cx),
        "/settings" => settings::view(s, cx),
        "/crosshair" => crosshair::view(s, cx),
        "/autoclicker" => auto_clicker::view(s, cx),
        "/disk-health" => disk_health::view(s, cx),
        "/overlay-panel" => overlay_panel::view(s, cx),
        "/delta-force" => delta_force::view(s, cx),
        "/delta-force/other-platforms" => other_gun_code_platforms::view(s, cx),
        "/delta-force/random-equipment" => delta_force_roulette::view(s, cx),
        "/delta-force/stats" => delta_stats::view(s, cx),
        "/delta-force/streamers" => streamer_directory::view(s, cx),
        "/gpu-rename" => gpu_rename::view(s, cx),
        "/cpu-rename" => cpu_rename::view(s, cx),
        "/mouse-polling" => mouse_polling::view(s, cx),
        "/game-tunnel" => game_tunnel::view(s, cx),
        "/resolution-converter" => resolution_converter::view(s, cx),
        "/optimize/shader-cache" => shader_cache::view(s, cx),
        "/optimize/pso-cache" => pso_cache::view(s, cx),
        "/optimize/power-management" => power_management::view(s, cx),
        "/optimize/storage-clean" => storage_clean::view(s, cx),
        "/optimize/startup-manager" => startup_manager::view(s, cx),
        "/system-optimizer" => system_optimizer::view(s, cx),
        "/optimize/network-optimizer" => network_optimizer::view(s, cx),
        "/optimize/peripheral-optimize" => peripheral_optimize::view(s, cx),
        "/optimize/windows-update" => windows_update::view(s, cx),
        "/optimize/cpu-scheduler" => cpu_scheduler::view(s, cx),
        "/dlss-preset" => d_l_s_s_preset::view(s, cx),
        "/audio-eq" => audio_eq::view(s, cx),
        "/nvidia-driver" => nvidia_driver::view(s, cx),
        "/nvidia-driver-download" => nvidia_driver_download::view(s, cx),
        "/steam" => steam::view(s, cx),
        "/minecraft" => minecraft::view(s, cx),
        "/minecraft/downloads" => minecraft::download_tasks::view(s, cx),
        "/minecraft/accounts" => minecraft::view(s, cx),
        "/music" => music::view(s, cx),
        "/custom" => custom::view(s, cx),
        "/speedtest" => speed_test::view(s, cx),
        "/runtime-repair" => runtime_repair::view(s, cx),
        "/dotnet-completion" => dotnet_completion::view(s, cx),
        "/app-manager" => app_manager::view(s, cx),
        "/vtx-virtualization" => vtx_virtualization::view(s, cx),
        "/hidden-features" => hidden_features::view(s, cx),
        "/context-menu" => context_menu_manager::view(s, cx),
        "/download-accelerator" => download_accelerator::view(s, cx),
        "/website-acceleration" => website_acceleration::view(s, cx),
        "/nic-aggregation" => nic_aggregation::view(s, cx),
        "/nvidia-recording" => nvidia_recording::view(s, cx),
        "/vac-repair" => vac_repair::view(s, cx),
        "/time-sync" => time_sync::view(s, cx),
        "/screen-test" => screen_test::view(s, cx),
        "/bsod-log" => bsod_log::view(s, cx),
        r if r.starts_with("/delta-force/streamers/") => streamer_profile::view(s, cx),
        "/optimize/ace-optimize" => anti_cheat_optimize::view(s, cx),
        _ => home::view(s, cx),
    }
}
pub fn poll_route(s: &mut AppState, now: f64, tx: &mut rune::Tx) -> bool {
    let autosave = minecraft::poll_autosave(s, now);
    let route_changed = match s.route.as_str() {
        "/" => home::poll(s, now, tx),
        "/tools" => tools::poll(s, now, tx),
        "/hardware" => hardware::poll(s, now, tx),
        "/builtin-tools" => builtin_tools::poll(s, now, tx),
        "/optimization" => optimize::poll(s, now, tx),
        "/optimize" => optimize::poll(s, now, tx),
        "/optimize/memory-cleanup" => memory_cleanup::poll(s, now, tx),
        "/optimize/game-process-optimize" => game_process_optimize::poll(s, now, tx),
        "/optimize/memory-limit" => memory_limit::poll(s, now, tx),
        "/display-filter" => display_filter::poll(s, now, tx),
        "/settings" => settings::poll(s, now, tx),
        "/crosshair" => crosshair::poll(s, now, tx),
        "/autoclicker" => auto_clicker::poll(s, now, tx),
        "/disk-health" => disk_health::poll(s, now, tx),
        "/overlay-panel" => overlay_panel::poll(s, now, tx),
        "/delta-force" => delta_force::poll(s, now, tx),
        "/delta-force/other-platforms" => other_gun_code_platforms::poll(s, now, tx),
        "/delta-force/random-equipment" => delta_force_roulette::poll(s, now, tx),
        "/delta-force/stats" => delta_stats::poll(s, now, tx),
        "/delta-force/streamers" => streamer_directory::poll(s, now, tx),
        "/gpu-rename" => gpu_rename::poll(s, now, tx),
        "/cpu-rename" => cpu_rename::poll(s, now, tx),
        "/mouse-polling" => mouse_polling::poll(s, now, tx),
        "/game-tunnel" => game_tunnel::poll(s, now, tx),
        "/resolution-converter" => resolution_converter::poll(s, now, tx),
        "/optimize/shader-cache" => shader_cache::poll(s, now, tx),
        "/optimize/pso-cache" => pso_cache::poll(s, now, tx),
        "/optimize/power-management" => power_management::poll(s, now, tx),
        "/optimize/storage-clean" => storage_clean::poll(s, now, tx),
        "/optimize/startup-manager" => startup_manager::poll(s, now, tx),
        "/system-optimizer" => system_optimizer::poll(s, now, tx),
        "/optimize/network-optimizer" => network_optimizer::poll(s, now, tx),
        "/optimize/peripheral-optimize" => peripheral_optimize::poll(s, now, tx),
        "/optimize/windows-update" => windows_update::poll(s, now, tx),
        "/optimize/cpu-scheduler" => cpu_scheduler::poll(s, now, tx),
        "/dlss-preset" => d_l_s_s_preset::poll(s, now, tx),
        "/audio-eq" => audio_eq::poll(s, now, tx),
        "/nvidia-driver" => nvidia_driver::poll(s, now, tx),
        "/nvidia-driver-download" => nvidia_driver_download::poll(s, now, tx),
        "/steam" => steam::poll(s, now, tx),
        "/minecraft" => minecraft::poll(s, now, tx),
        "/minecraft/downloads" => minecraft::download_tasks::poll(s, now, tx),
        "/minecraft/accounts" => minecraft::accounts::poll(s, now, tx),
        "/music" => music::poll(s, now, tx),
        "/custom" => custom::poll(s, now, tx),
        "/speedtest" => speed_test::poll(s, now, tx),
        "/runtime-repair" => runtime_repair::poll(s, now, tx),
        "/dotnet-completion" => dotnet_completion::poll(s, now, tx),
        "/app-manager" => app_manager::poll(s, now, tx),
        "/vtx-virtualization" => vtx_virtualization::poll(s, now, tx),
        "/hidden-features" => hidden_features::poll(s, now, tx),
        "/context-menu" => context_menu_manager::poll(s, now, tx),
        "/download-accelerator" => download_accelerator::poll(s, now, tx),
        "/website-acceleration" => website_acceleration::poll(s, now, tx),
        "/nic-aggregation" => nic_aggregation::poll(s, now, tx),
        "/nvidia-recording" => nvidia_recording::poll(s, now, tx),
        "/vac-repair" => vac_repair::poll(s, now, tx),
        "/time-sync" => time_sync::poll(s, now, tx),
        "/screen-test" => screen_test::poll(s, now, tx),
        "/bsod-log" => bsod_log::poll(s, now, tx),
        r if r.starts_with("/delta-force/streamers/") => streamer_profile::poll(s, now, tx),
        "/optimize/ace-optimize" => anti_cheat_optimize::poll(s, now, tx),
        _ => home::poll(s, now, tx),
    };
    autosave || route_changed
}
