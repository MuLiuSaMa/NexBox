//! Windows 系统代理接管与所有权校验恢复。

use crate::nic_aggregation::config::journal_path;
use serde::{Deserialize, Serialize};
use std::fs;
use std::time::{SystemTime, UNIX_EPOCH};

#[derive(Clone, Debug, Default, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "camelCase", default)]
pub struct ProxySnapshot {
    pub proxy_enable: Option<u32>,
    pub proxy_server: Option<String>,
    pub proxy_override: Option<String>,
    pub auto_config_url: Option<String>,
}

#[derive(Clone, Debug, Default, Serialize, Deserialize)]
#[serde(rename_all = "camelCase", default)]
pub struct ExistingProxyView {
    pub enabled: bool,
    pub server: String,
    pub auto_config_url: String,
}

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
struct ProxyJournal {
    version: u32,
    owned_proxy: String,
    snapshot: ProxySnapshot,
    started_at: u64,
}

#[derive(Debug, PartialEq, Eq)]
pub enum RestoreOutcome {
    /// 没有恢复日志，无需恢复
    Nothing,
    Restored,
    ForeignModified,
    RestoreFailed(String),
}

impl RestoreOutcome {
    pub fn state_code(&self) -> &'static str {
        match self {
            RestoreOutcome::Nothing | RestoreOutcome::Restored => "disabled",
            RestoreOutcome::ForeignModified => "foreign_modified",
            RestoreOutcome::RestoreFailed(_) => "restore_failed",
        }
    }
}

fn now_ms() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map(|d| d.as_millis() as u64)
        .unwrap_or(0)
}

fn write_atomic(path: &std::path::Path, body: &str) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("创建目录失败：{e}"))?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, body.as_bytes()).map_err(|e| format!("写入文件失败：{e}"))?;
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("保存文件失败：{e}")
    })?;
    Ok(())
}

fn remove_journal() {
    let _ = fs::remove_file(journal_path());
}

/// 合并系统代理例外列表，保证本地地址不走代理。
pub fn merge_override(existing: Option<&str>) -> String {
    let mut items: Vec<String> = Vec::new();
    for item in existing.unwrap_or("").split(';').map(|s| s.trim()).filter(|s| !s.is_empty()) {
        if !items.iter().any(|x: &String| x.eq_ignore_ascii_case(item)) {
            items.push(item.to_string());
        }
    }
    for required in ["<local>", "127.*", "localhost"] {
        if !items.iter().any(|x| x.eq_ignore_ascii_case(required)) {
            items.push(required.to_string());
        }
    }
    items.join(";")
}

/// 仅当系统代理仍指向本程序且未被写入 PAC 时才允许恢复。
pub fn should_restore(current: &ProxySnapshot, owned_proxy: &str) -> bool {
    let enabled = current.proxy_enable.unwrap_or(0) != 0;
    let server_matches = current
        .proxy_server
        .as_deref()
        .map(|s| s.trim().eq_ignore_ascii_case(owned_proxy.trim()))
        .unwrap_or(false);
    let pac_empty = current
        .auto_config_url
        .as_deref()
        .map(|s| s.trim().is_empty())
        .unwrap_or(true);
    enabled && server_matches && pac_empty
}

fn snapshot_from_parts(
    proxy_enable: Option<u32>,
    proxy_server: Option<String>,
    proxy_override: Option<String>,
    auto_config_url: Option<String>,
) -> ProxySnapshot {
    ProxySnapshot {
        proxy_enable,
        proxy_server,
        proxy_override,
        auto_config_url,
    }
}

pub fn existing_view_from_snapshot(snap: &ProxySnapshot) -> ExistingProxyView {
    ExistingProxyView {
        enabled: snap.proxy_enable.unwrap_or(0) != 0,
        server: snap.proxy_server.clone().unwrap_or_default(),
        auto_config_url: snap.auto_config_url.clone().unwrap_or_default(),
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use std::io;
    use winreg::enums::{HKEY_CURRENT_USER, KEY_READ, KEY_SET_VALUE};
    use winreg::RegKey;

    const INET_KEY: &str = r"Software\Microsoft\Windows\CurrentVersion\Internet Settings";

    fn open_key(write: bool) -> io::Result<RegKey> {
        let flags = if write { KEY_READ | KEY_SET_VALUE } else { KEY_READ };
        RegKey::predef(HKEY_CURRENT_USER).open_subkey_with_flags(INET_KEY, flags)
    }

    pub fn read_snapshot() -> Result<ProxySnapshot, String> {
        let key = match open_key(false) {
            Ok(k) => k,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(ProxySnapshot::default()),
            Err(e) => return Err(format!("读取系统代理设置失败：{e}")),
        };
        let proxy_enable = key.get_value::<u32, _>("ProxyEnable").ok();
        let proxy_server = key.get_value::<String, _>("ProxyServer").ok();
        let proxy_override = key.get_value::<String, _>("ProxyOverride").ok();
        let auto_config_url = key.get_value::<String, _>("AutoConfigURL").ok();
        Ok(snapshot_from_parts(
            proxy_enable,
            proxy_server,
            proxy_override,
            auto_config_url,
        ))
    }

    fn delete_if_exists(key: &RegKey, name: &str) -> io::Result<()> {
        match key.delete_value(name) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    }

    fn apply_snapshot(key: &RegKey, snap: &ProxySnapshot) -> io::Result<()> {
        match snap.proxy_enable {
            Some(v) => key.set_value("ProxyEnable", &v)?,
            None => delete_if_exists(key, "ProxyEnable")?,
        }
        match &snap.proxy_server {
            Some(v) => key.set_value("ProxyServer", v)?,
            None => delete_if_exists(key, "ProxyServer")?,
        }
        match &snap.proxy_override {
            Some(v) => key.set_value("ProxyOverride", v)?,
            None => delete_if_exists(key, "ProxyOverride")?,
        }
        match &snap.auto_config_url {
            Some(v) => key.set_value("AutoConfigURL", v)?,
            None => delete_if_exists(key, "AutoConfigURL")?,
        }
        Ok(())
    }

    fn notify_wininet() {
        use windows_sys::Win32::Networking::WinInet::{
            InternetSetOptionW, INTERNET_OPTION_REFRESH, INTERNET_OPTION_SETTINGS_CHANGED,
        };
        unsafe {
            let _ = InternetSetOptionW(
                std::ptr::null(),
                INTERNET_OPTION_SETTINGS_CHANGED,
                std::ptr::null(),
                0,
            );
            let _ = InternetSetOptionW(std::ptr::null(), INTERNET_OPTION_REFRESH, std::ptr::null(), 0);
        }
    }

    pub fn takeover(owned_proxy: &str) -> Result<ProxySnapshot, String> {
        let snapshot = read_snapshot()?;
        let journal = ProxyJournal {
            version: 1,
            owned_proxy: owned_proxy.to_string(),
            snapshot: snapshot.clone(),
            started_at: now_ms(),
        };
        let body = serde_json::to_string_pretty(&journal).map_err(|e| format!("序列化恢复日志失败：{e}"))?;
        write_atomic(&journal_path(), &body).map_err(|e| format!("写入恢复日志失败：{e}"))?;

        let key = match open_key(true) {
            Ok(k) => k,
            Err(e) => {
                remove_journal();
                return Err(format!("打开系统代理注册表项失败：{e}"));
            }
        };
        let merged_override = merge_override(snapshot.proxy_override.as_deref());
        let write_result = (|| -> io::Result<()> {
            key.set_value("ProxyServer", &owned_proxy.to_string())?;
            key.set_value("ProxyOverride", &merged_override)?;
            key.set_value("ProxyEnable", &1u32)?;
            delete_if_exists(&key, "AutoConfigURL")?;
            Ok(())
        })();
        if let Err(e) = write_result {
            let _ = apply_snapshot(&key, &snapshot);
            drop(key);
            notify_wininet();
            remove_journal();
            return Err(format!("写入系统代理设置失败：{e}"));
        }
        drop(key);
        notify_wininet();
        Ok(snapshot)
    }

    pub fn restore_if_owned() -> RestoreOutcome {
        let path = journal_path();
        let text = match fs::read_to_string(&path) {
            Ok(text) => text,
            Err(e) if e.kind() == io::ErrorKind::NotFound => return RestoreOutcome::Nothing,
            Err(e) => return RestoreOutcome::RestoreFailed(format!("读取恢复日志失败：{e}")),
        };
        let journal: ProxyJournal = match serde_json::from_str(&text) {
            Ok(j) => j,
            Err(_) => {
                remove_journal();
                return RestoreOutcome::Nothing;
            }
        };
        let current = match read_snapshot() {
            Ok(c) => c,
            Err(e) => return RestoreOutcome::RestoreFailed(e),
        };
        if !should_restore(&current, &journal.owned_proxy) {
            remove_journal();
            return RestoreOutcome::ForeignModified;
        }
        let key = match open_key(true) {
            Ok(k) => k,
            Err(e) => return RestoreOutcome::RestoreFailed(format!("打开系统代理注册表项失败：{e}")),
        };
        if let Err(e) = apply_snapshot(&key, &journal.snapshot) {
            return RestoreOutcome::RestoreFailed(format!("恢复系统代理设置失败：{e}"));
        }
        drop(key);
        notify_wininet();
        remove_journal();
        RestoreOutcome::Restored
    }

    pub fn read_existing() -> ExistingProxyView {
        match read_snapshot() {
            Ok(snap) => existing_view_from_snapshot(&snap),
            Err(_) => ExistingProxyView::default(),
        }
    }

    pub fn recover_if_needed_outcome() -> RestoreOutcome {
        let outcome = restore_if_owned();
        match &outcome {
            RestoreOutcome::Restored => log::info!("[nic_aggregation] 已恢复上次遗留的系统代理设置"),
            RestoreOutcome::ForeignModified => {
                log::warn!("[nic_aggregation] 检测到系统代理已被其他程序修改，跳过恢复")
            }
            RestoreOutcome::RestoreFailed(e) => {
                log::warn!("[nic_aggregation] 恢复系统代理失败：{e}")
            }
            RestoreOutcome::Nothing => {}
        }
        outcome
    }

    pub fn recover_if_needed() {
        let _ = recover_if_needed_outcome();
    }
}

#[cfg(not(windows))]
mod win {
    use super::*;
    pub fn restore_if_owned() -> RestoreOutcome {
        RestoreOutcome::Nothing
    }
    pub fn read_existing() -> ExistingProxyView {
        ExistingProxyView::default()
    }
    pub fn recover_if_needed_outcome() -> RestoreOutcome {
        RestoreOutcome::Nothing
    }
    pub fn recover_if_needed() {}
}

pub use win::{read_existing, recover_if_needed, recover_if_needed_outcome, restore_if_owned};
#[cfg(windows)]
pub use win::takeover;

#[cfg(not(windows))]
pub fn takeover(_owned_proxy: &str) -> Result<ProxySnapshot, String> {
    Err("系统代理接管仅支持 Windows".to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn merge_override_preserves_and_appends_local_bypass() {
        let merged = merge_override(Some("*.local; 10.* ; *.local"));
        assert_eq!(merged, "*.local;10.*;<local>;127.*;localhost");
        let empty = merge_override(None);
        assert_eq!(empty, "<local>;127.*;localhost");
    }

    #[test]
    fn ownership_requires_enabled_matching_server_and_no_pac() {
        let own = "127.0.0.1:10801";
        let good = ProxySnapshot {
            proxy_enable: Some(1),
            proxy_server: Some(own.into()),
            proxy_override: None,
            auto_config_url: None,
        };
        assert!(should_restore(&good, own));
        let disabled = ProxySnapshot { proxy_enable: Some(0), ..good.clone() };
        assert!(!should_restore(&disabled, own));
        let foreign = ProxySnapshot { proxy_server: Some("127.0.0.1:7890".into()), ..good.clone() };
        assert!(!should_restore(&foreign, own));
        let pac = ProxySnapshot { auto_config_url: Some("http://pac".into()), ..good.clone() };
        assert!(!should_restore(&pac, own));
        let empty_pac = ProxySnapshot { auto_config_url: Some("".into()), ..good };
        assert!(should_restore(&empty_pac, own));
    }

    #[test]
    fn restore_outcome_codes() {
        assert_eq!(RestoreOutcome::Restored.state_code(), "disabled");
        assert_eq!(RestoreOutcome::Nothing.state_code(), "disabled");
        assert_eq!(RestoreOutcome::ForeignModified.state_code(), "foreign_modified");
        assert_eq!(RestoreOutcome::RestoreFailed("x".into()).state_code(), "restore_failed");
    }
}
