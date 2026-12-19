//! 联机组件需要的 Windows 防火墙规则。
//!
//! 只为 `easytier-core.exe` 放行入站（程序级），不对游戏端口或网卡做任何放行。
//! 应用启动时已经通过 UAC 提权（见 main.rs 的 ensure_elevation），可直接修改规则。
//! 用 PowerShell 的 NetFirewallRule cmdlet 而不是 netsh：路径里可能有空格或中文。

use std::path::Path;
use std::time::Duration;

pub const RULE_NAME: &str = "新境盒·游戏联机组件";

const NO_WINDOW: u32 = 0x0800_0000;

fn escape(value: &str) -> String {
    value.replace('\'', "''")
}

async fn run_powershell(script: String, timeout: Duration) -> (bool, String) {
    let mut cmd = tokio::process::Command::new("powershell.exe");
    cmd.args([
        "-NoProfile",
        "-NonInteractive",
        "-ExecutionPolicy",
        "Bypass",
        "-Command",
        &script,
    ])
    .stdin(std::process::Stdio::null())
    .stdout(std::process::Stdio::piped())
    .stderr(std::process::Stdio::piped())
    .kill_on_drop(true);
    #[cfg(windows)]
    {
        cmd.creation_flags(NO_WINDOW);
    }
    match tokio::time::timeout(timeout, cmd.output()).await {
        Ok(Ok(output)) => {
            let mut text = String::from_utf8_lossy(&output.stdout).to_string();
            text.push_str(&String::from_utf8_lossy(&output.stderr));
            (output.status.success(), text)
        }
        Ok(Err(e)) => (false, format!("无法执行 PowerShell: {e}")),
        Err(_) => (false, "执行 PowerShell 超时".to_string()),
    }
}

fn is_access_denied(output: &str) -> bool {
    let lower = output.to_ascii_lowercase();
    output.contains("拒绝访问")
        || lower.contains("access is denied")
        || lower.contains("denied")
        || lower.contains("elevation")
        || lower.contains("permission")
}

/// 确保只针对联机组件的程序级入站规则存在；返回 (是否成功, 说明)。
pub async fn ensure_component_rule(core_path: &Path) -> (bool, String) {
    if !core_path.exists() {
        return (false, "联机组件还没下载好，无法放行防火墙".to_string());
    }
    let name = escape(RULE_NAME);
    let exe = escape(&core_path.display().to_string());
    let script = format!(
        "$n = '{name}'; $exe = '{exe}'; \
         if (-not (Get-NetFirewallRule -DisplayName $n -ErrorAction SilentlyContinue)) {{ \
           New-NetFirewallRule -DisplayName $n -Direction Inbound -Action Allow -Program $exe -Profile Any -ErrorAction Stop | Out-Null; \
           'created' \
         }} else {{ 'exists' }}"
    );
    let (ok, output) = run_powershell(script, Duration::from_secs(45)).await;
    if !ok {
        if is_access_denied(&output) {
            return (false, "没有权限修改防火墙，请以管理员身份运行".to_string());
        }
        return (false, "防火墙放行失败（不影响已有规则）".to_string());
    }
    if output.contains("created") {
        (true, "已放行联机组件".to_string())
    } else {
        (true, "防火墙规则已存在".to_string())
    }
}

/// 是否已存在本工具创建的规则。
pub async fn has_rule() -> bool {
    let name = escape(RULE_NAME);
    let script = format!(
        "$r = Get-NetFirewallRule -DisplayName '{name}' -ErrorAction SilentlyContinue; \
         if ($r) {{ 'present' }} else {{ 'absent' }}"
    );
    let (ok, output) = run_powershell(script, Duration::from_secs(30)).await;
    ok && output.contains("present")
}

pub async fn remove_all() -> Result<String, String> {
    let name = escape(RULE_NAME);
    let script = format!(
        "Remove-NetFirewallRule -DisplayName '{name}' -ErrorAction SilentlyContinue; 'done'"
    );
    let (ok, output) = run_powershell(script, Duration::from_secs(30)).await;
    if ok && output.contains("done") {
        Ok("已清理本工具添加的防火墙规则".to_string())
    } else if is_access_denied(&output) {
        Err("没有权限修改防火墙，请以管理员身份运行".to_string())
    } else {
        Err("清理防火墙规则失败".to_string())
    }
}
