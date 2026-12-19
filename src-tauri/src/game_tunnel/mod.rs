//! 游戏联机助手：基于 EasyTier 免登录虚拟网络的联机工具。
//!
//! 房间码 / 邀请码协议与图吧工具箱 CE 互通；不装虚拟网卡驱动，走 no_tun 模式 + 本机端口转发。

pub mod announcer;
pub mod component;
pub mod config;
pub mod firewall;
pub mod instance;
pub mod probe;
pub mod room_code;
pub mod session;

use serde::Serialize;
use tauri::AppHandle;

use config::{CustomGame, GameTunnelSettings, Protocol};
use probe::PortProbe;
use session::{manager, GameTunnelState};

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ComponentInfo {
    pub ready: bool,
    pub version: String,
    pub arch: String,
    pub install_dir: String,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct DiagnosticsView {
    pub component: ComponentInfo,
    pub firewall_rule_present: bool,
    pub session: GameTunnelState,
    pub recent_log: Vec<String>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
pub struct ConfigView {
    pub settings: GameTunnelSettings,
    pub custom_games: Vec<CustomGame>,
}

#[tauri::command]
pub async fn game_tunnel_get_state(app: AppHandle) -> Result<GameTunnelState, String> {
    Ok(manager(&app).snapshot())
}

#[tauri::command]
pub async fn game_tunnel_prepare(app: AppHandle) -> Result<(), String> {
    manager(&app).prepare().await
}

#[tauri::command]
pub async fn game_tunnel_start_host(
    app: AppHandle,
    game_name: String,
    port: u16,
    protocol: Protocol,
    uses_lan_discovery: bool,
) -> Result<(), String> {
    manager(&app)
        .start_host(game_name, port, protocol, uses_lan_discovery)
        .await
}

#[tauri::command]
pub async fn game_tunnel_start_join(app: AppHandle, invite_text: String) -> Result<(), String> {
    manager(&app).start_join(&invite_text).await
}

#[tauri::command]
pub async fn game_tunnel_stop(app: AppHandle) -> Result<(), String> {
    manager(&app).stop();
    Ok(())
}

#[tauri::command]
pub fn game_tunnel_get_config(app: AppHandle) -> Result<ConfigView, String> {
    let manager = manager(&app);
    Ok(ConfigView {
        settings: config::load_settings(manager.data_dir()),
        custom_games: config::load_custom_games(manager.data_dir()),
    })
}

#[tauri::command]
pub fn game_tunnel_save_settings(
    app: AppHandle,
    settings: GameTunnelSettings,
) -> Result<(), String> {
    config::save_settings(manager(&app).data_dir(), &settings)
}

#[tauri::command]
pub fn game_tunnel_save_custom_games(
    app: AppHandle,
    games: Vec<CustomGame>,
) -> Result<(), String> {
    config::save_custom_games(manager(&app).data_dir(), &games)
}

#[tauri::command]
pub async fn game_tunnel_diagnostics(app: AppHandle) -> Result<DiagnosticsView, String> {
    let manager = manager(&app);
    let dir = manager.data_dir();
    // 重新检测时强制重新校验组件文件
    component::invalidate();
    let component_ready = component::is_ready(dir);
    let firewall_rule_present = firewall::has_rule().await;
    let recent_log = manager.instance_log_tail();
    Ok(DiagnosticsView {
        component: ComponentInfo {
            ready: component_ready,
            version: component::VERSION.to_string(),
            arch: component::arch().to_string(),
            install_dir: component::install_dir(dir).display().to_string(),
        },
        firewall_rule_present,
        session: manager.snapshot(),
        recent_log,
    })
}

#[tauri::command]
pub async fn game_tunnel_probe_port(port: u16) -> Result<PortProbe, String> {
    if port == 0 {
        return Err("端口不合法（应在 1-65535 之间）".to_string());
    }
    Ok(probe::probe(port).await)
}

#[tauri::command]
pub async fn game_tunnel_remove_firewall_rules() -> Result<String, String> {
    firewall::remove_all().await
}

#[tauri::command]
pub async fn game_tunnel_uninstall_component(app: AppHandle) -> Result<(), String> {
    let manager = manager(&app);
    if manager.is_active() {
        return Err("请先停止联机再删除联机组件".to_string());
    }
    component::uninstall(manager.data_dir())?;
    manager.publish_state();
    Ok(())
}
