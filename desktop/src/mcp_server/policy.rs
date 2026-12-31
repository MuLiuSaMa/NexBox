use serde_json::Value;

use super::catalog::{group_def, SafetyTier};
use super::config::McpConfig;

pub struct GateTarget {
    pub policy_key: String,
    pub label: String,
    pub group: String,
    pub tier: SafetyTier,
    pub canonical: Option<String>,
}

pub fn group_default_on(group_id: &str) -> bool {
    group_def(group_id).map(|g| g.default_on).unwrap_or(false)
}

pub fn group_enabled(cfg: &McpConfig, group_id: &str) -> bool {
    cfg.group_enabled.get(group_id).copied().unwrap_or_else(|| group_default_on(group_id))
}

pub fn switch_on(cfg: &McpConfig, policy_key: &str, group_id: &str) -> bool {
    cfg.overrides.get(policy_key).copied().unwrap_or_else(|| group_enabled(cfg, group_id))
}

pub fn check_switches(target: &GateTarget, cfg: &McpConfig) -> Result<(), String> {
    if !cfg.enabled {
        return Err("MCP 服务总开关未开启，本次调用已拒绝".to_string());
    }
    match cfg.overrides.get(&target.policy_key).copied() {
        Some(false) => {
            return Err(format!(
                "命令/工具「{}」已被单独开关禁用。请在 设置 → MCP → 命令与工具列表 中重新开启或点「跟随分组」恢复",
                target.label
            ));
        }
        Some(true) => {}
        None => {
            if !group_enabled(cfg, &target.group) {
                let glabel = group_def(&target.group).map(|g| g.label).unwrap_or(target.group.as_str());
                let extra = if target.tier != SafetyTier::ReadOnly && cfg.read_only {
                    "；另注意当前只读模式开启时写操作仍会被拦截".to_string()
                } else {
                    String::new()
                };
                return Err(format!(
                    "所属分组「{glabel}」未开启（分组开关控制整组可达性，含组内查询）。请由用户在 设置 → MCP → 分组开关 开启「{glabel}」，或在命令列表中单独开启该项{extra}"
                ));
            }
        }
    }

    if cfg.read_only {
        match target.tier {
            SafetyTier::ReadOnly => {}
            SafetyTier::LightControl => {
                if !cfg.allow_light_in_readonly {
                    return Err(format!(
                        "只读模式下未允许轻量控制（「只读模式下允许轻量控制」已关闭），已拦截「{}」。单项开关不能绕过只读模式",
                        target.label
                    ));
                }
            }
            SafetyTier::SystemWrite | SafetyTier::Destructive => {
                return Err(format!(
                    "当前处于只读模式，已拦截{}操作「{}」。单项开关不能绕过只读模式；如需执行，请由用户在 设置 → MCP 关闭「只读模式」",
                    if target.tier == SafetyTier::Destructive { "破坏性" } else { "系统写入" },
                    target.label
                ));
            }
        }
    }
    Ok(())
}

pub fn check_confirm(target: &GateTarget, args: &Value, cfg: &McpConfig) -> Option<String> {
    if !cfg.confirm_destructive || target.tier != SafetyTier::Destructive {
        return None;
    }
    if args.get("confirm").and_then(Value::as_bool) == Some(true) {
        return None;
    }
    let impact = target
        .canonical
        .as_deref()
        .and_then(|c| {
            super::curated::DESTRUCTIVE_IMPACT
                .iter()
                .find(|(key, _)| *key == c)
                .map(|(_, text)| *text)
        })
        .unwrap_or("此操作属于不可逆或高影响系统变更，执行后可能无法直接撤销");
    Some(impact.to_string())
}

pub fn evaluate_item(cfg: &McpConfig, policy_key: &str, label: &str, group: &str, tier: SafetyTier) -> (bool, bool, Option<String>) {
    let sw = switch_on(cfg, policy_key, group);
    let target = GateTarget {
        policy_key: policy_key.to_string(),
        label: label.to_string(),
        group: group.to_string(),
        tier,
        canonical: None,
    };
    match check_switches(&target, cfg) {
        Ok(()) => (sw, true, None),
        Err(e) => (sw, false, Some(e)),
    }
}

