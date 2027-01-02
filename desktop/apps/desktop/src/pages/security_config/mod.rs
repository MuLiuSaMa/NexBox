//! 安全配置：只读查看 Windows 安全中心、卡巴斯基与火绒的防护状态。
//!
//! 性能与隐私约定：
//! - 总开关默认关闭；关闭时本页面不会发起任何后端查询或后台任务；
//! - 开启后只在首次开启、重新进入页面（30 秒缓存过期后）或手动刷新时查询一次；
//! - 不做定时轮询，不写入历史记录，不修改任何安全软件设置。

use std::time::Duration;

use rune::{col, el, icon, row, text, Color, Cx, El, Tx};
use serde::Deserialize;
use serde_json::json;

use crate::api;
use crate::i18n::{t, tf};
use crate::icons;
use crate::pages::cpu_scheduler::common::{self, ActionBtn};
use crate::state::AppState;
use crate::theme::ts;
use crate::ui;
use crate::widgets::{self, liquid_glass_card, GlassCardOpts};

const SETTING_KEY: &str = "security-config-enabled";
const CACHE_TTL_SEC: f64 = 30.0;

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct ProviderStatus {
    pub id: String,
    pub display_name: String,
    pub installed: bool,
    pub available: bool,
    pub unavailable_reason: Option<String>,
    pub protection_state: String,
    pub signature_state: String,
    pub source: String,
}

#[derive(Clone, Debug, Default, Deserialize)]
#[serde(default, rename_all = "camelCase")]
pub struct Snapshot {
    pub checked_at: i64,
    pub windows_security_center_available: bool,
    pub windows_security_center_reason: Option<String>,
    pub providers: Vec<ProviderStatus>,
}

pub struct State {
    pub inited: bool,
    pub enabled: bool,
    pub loading: bool,
    pub snapshot: Option<Snapshot>,
    pub error: Option<String>,
    pub spin_angle: f32,
    pub request_seq: u64,
    pub active_tag: String,
    pub last_check_mono: f64,
    pub last_poll_mono: f64,
}

impl Default for State {
    fn default() -> Self {
        Self {
            inited: false,
            enabled: false,
            loading: false,
            snapshot: None,
            error: None,
            spin_angle: 0.0,
            request_seq: 0,
            active_tag: String::new(),
            last_check_mono: 0.0,
            last_poll_mono: 0.0,
        }
    }
}

fn ic(name: &str, size: f32, color: Color) -> El {
    icons::by_name(name)
        .map(|i| icon(i, size).color(color))
        .unwrap_or_else(|| el().size(size, size))
}

fn start_check(s: &mut AppState) {
    let (old_tag, tag) = {
        let st = &mut s.pages.security_config;
        if !st.enabled || st.loading {
            return;
        }
        st.request_seq += 1;
        st.loading = true;
        st.error = None;
        let old_tag = std::mem::take(&mut st.active_tag);
        let tag = format!("security_config.check.{}", st.request_seq);
        st.active_tag = tag.clone();
        (old_tag, tag)
    };
    // 清理上一次被取消请求可能残留的结果，避免无界堆积。
    if !old_tag.is_empty() {
        let _ = s.take_query(&old_tag);
    }
    api::spawn_call(&tag, "get_security_config_status", json!({}));
}

fn set_enabled(s: &mut AppState, on: bool) {
    api::write_setting(SETTING_KEY, &on);
    let mut start = false;
    {
        let st = &mut s.pages.security_config;
        st.enabled = on;
        st.error = None;
        if on {
            st.snapshot = None;
            st.loading = false;
            st.request_seq += 1;
            start = true;
        } else {
            // 关闭后立即停止展示；保留 active_tag 让 poll 丢弃在途结果并清理结果槽。
            st.request_seq += 1;
            st.loading = false;
            st.snapshot = None;
        }
    }
    if start {
        start_check(s);
    }
}

fn unix_now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

fn format_checked_at(ms: i64) -> String {
    use chrono::TimeZone;
    chrono::Local
        .timestamp_millis_opt(ms)
        .single()
        .map(|dt| dt.format("%Y-%m-%d %H:%M:%S").to_string())
        .unwrap_or_default()
}

fn provider_label(id: &str) -> String {
    match id {
        "defender" => t("securityConfig.providers.defender"),
        "kaspersky" => t("securityConfig.providers.kaspersky"),
        "huorong" => t("securityConfig.providers.huorong"),
        _ => id.to_string(),
    }
}

fn provider_icon(id: &str) -> &'static str {
    match id {
        "defender" => "ShieldCheck",
        "kaspersky" => "Shield",
        "huorong" => "ShieldAlert",
        _ => "Shield",
    }
}

fn provider_color(id: &str, pal: &crate::theme::Pal) -> Color {
    match id {
        "defender" => pal.blue,
        "kaspersky" => pal.green,
        "huorong" => pal.yellow,
        _ => pal.accent,
    }
}

fn protection_state_label(state: &str) -> String {
    match state {
        "enabled" => t("securityConfig.status.enabled"),
        "disabled" => t("securityConfig.status.disabled"),
        "snoozed" => t("securityConfig.status.snoozed"),
        "expired" => t("securityConfig.status.expired"),
        _ => t("securityConfig.status.unknown"),
    }
}

fn signature_state_label(state: &str) -> String {
    match state {
        "up_to_date" => t("securityConfig.signature.upToDate"),
        "outdated" => t("securityConfig.signature.outdated"),
        _ => t("securityConfig.status.unknown"),
    }
}

fn source_label(source: &str) -> String {
    match source {
        "windows_security_center" => t("securityConfig.source.windowsSecurityCenter"),
        "defender_wmi" => t("securityConfig.source.defenderWmi"),
        "registry" => t("securityConfig.source.registry"),
        _ => t("securityConfig.source.none"),
    }
}

fn detail_row(label: String, value: String, pal: &crate::theme::Pal) -> El {
    row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(12.0)
        .child(text(label).font(ts(13.0, 400.0)).color(pal.text_secondary))
        .child(text(value).font(ts(13.0, 500.0)).color(pal.text))
}

fn provider_card(p: &ProviderStatus, s: &AppState) -> El {
    let pal = s.pal();
    let (badge_text, badge_bg, badge_fg) = if !p.available {
        (t("securityConfig.status.unavailable"), pal.red_bg, pal.red)
    } else if !p.installed {
        (
            t("securityConfig.status.notInstalled"),
            pal.plain_state_bg,
            pal.text_secondary,
        )
    } else {
        match p.protection_state.as_str() {
            "enabled" => (t("securityConfig.status.enabled"), pal.green_bg, pal.green),
            "disabled" => (t("securityConfig.status.disabled"), pal.red_bg, pal.red),
            "snoozed" => (
                t("securityConfig.status.snoozed"),
                pal.yellow_bg,
                pal.yellow,
            ),
            "expired" => (
                t("securityConfig.status.expired"),
                pal.yellow_bg,
                pal.yellow,
            ),
            _ => (
                t("securityConfig.status.unknown"),
                pal.yellow_bg,
                pal.yellow,
            ),
        }
    };

    let mut body = col().w_full().padding(16.0).gap(12.0);
    body = body.child(
        row()
            .w_full()
            .justify_between()
            .items_center()
            .gap(12.0)
            .child(
                row()
                    .gap(8.0)
                    .items_center()
                    .grow(1.0)
                    .min_w(0.0)
                    .child(ic(provider_icon(&p.id), 20.0, provider_color(&p.id, &pal)))
                    .child(
                        text(provider_label(&p.id))
                            .font(ts(15.0, 600.0))
                            .color(pal.text)
                            .truncate(),
                    ),
            )
            .child(
                row()
                    .px(12.0)
                    .py(4.0)
                    .radius(999.0)
                    .fill(badge_bg)
                    .child(text(badge_text).font(ts(12.0, 600.0)).color(badge_fg)),
            ),
    );

    if !p.available {
        let reason = p
            .unavailable_reason
            .clone()
            .filter(|r| !r.trim().is_empty())
            .unwrap_or_else(|| t("securityConfig.unavailableDefault"));
        body = body
            .child(
                text(reason)
                    .font(ts(13.0, 400.0))
                    .color(pal.text_secondary)
                    .wrap()
                    .w_full(),
            )
            .child(
                text(t("securityConfig.unavailableNoRecord"))
                    .font(ts(12.0, 400.0))
                    .color(pal.text_muted)
                    .wrap()
                    .w_full(),
            );
    } else if !p.installed {
        body = body.child(
            text(t("securityConfig.notInstalledDesc"))
                .font(ts(13.0, 400.0))
                .color(pal.text_secondary)
                .wrap()
                .w_full(),
        );
    } else {
        if !p.display_name.trim().is_empty() {
            body = body.child(detail_row(
                t("securityConfig.detail.detectedName"),
                p.display_name.clone(),
                &pal,
            ));
        }
        body = body
            .child(detail_row(
                t("securityConfig.detail.realtimeProtection"),
                protection_state_label(&p.protection_state),
                &pal,
            ))
            .child(detail_row(
                t("securityConfig.detail.signature"),
                signature_state_label(&p.signature_state),
                &pal,
            ))
            .child(detail_row(
                t("securityConfig.detail.source"),
                source_label(&p.source),
                &pal,
            ));
        if p.source == "registry" {
            body = body.child(
                text(t("securityConfig.registryHint"))
                    .font(ts(12.0, 400.0))
                    .color(pal.text_muted)
                    .wrap()
                    .w_full(),
            );
        }
    }

    liquid_glass_card(body, s, GlassCardOpts::default())
        .w_full()
        .key(format!("security-config-card-{}", p.id))
}

pub fn view(s: &AppState, _cx: &mut Cx<AppState>) -> El {
    let pal = s.pal();
    let st = &s.pages.security_config;

    let mut root = col()
        .w_full()
        .pt(32.0)
        .pb(24.0)
        .gap(24.0)
        .child(widgets::page_header_mb(
            &t("securityConfig.pageTitle"),
            None,
            true,
            0.0,
            s,
        ))
        .child(
            text(t("securityConfig.pageDesc"))
                .font(ts(14.0, 400.0))
                .color(pal.text_secondary)
                .w_full()
                .wrap(),
        );

    let master_body = row()
        .w_full()
        .items_center()
        .justify_between()
        .gap(16.0)
        .child(
            col()
                .gap(6.0)
                .grow(1.0)
                .min_w(0.0)
                .child(
                    text(t("securityConfig.masterTitle"))
                        .font(ts(15.0, 600.0))
                        .color(pal.text),
                )
                .child(
                    text(t("securityConfig.masterDesc"))
                        .font(ts(12.0, 400.0))
                        .color(pal.text_secondary)
                        .wrap()
                        .w_full(),
                ),
        )
        .child(ui::theme_switch(
            "security-config-master-switch",
            st.enabled,
            s,
            |s: &mut AppState, on: bool, _tx: &mut Tx| {
                set_enabled(s, on);
            },
        ));
    root = root.child(liquid_glass_card(master_body, s, GlassCardOpts::default()));

    if !st.enabled {
        let off_body = col()
            .w_full()
            .gap(6.0)
            .child(
                text(t("securityConfig.offTitle"))
                    .font(ts(14.0, 600.0))
                    .color(pal.text),
            )
            .child(
                text(t("securityConfig.offDesc"))
                    .font(ts(12.0, 400.0))
                    .color(pal.text_secondary)
                    .wrap()
                    .w_full(),
            );
        root = root.child(liquid_glass_card(off_body, s, GlassCardOpts::default()));
    } else {
        let mut bar = row()
            .w_full()
            .items_center()
            .justify_between()
            .gap(12.0)
            .flex_wrap();
        let mut info = col().gap(3.0).min_w(0.0);
        if st.loading {
            info = info.child(
                row()
                    .gap(8.0)
                    .items_center()
                    .child(ui::controls::spinner(16.0, pal.accent, st.spin_angle))
                    .child(
                        text(t("securityConfig.checking"))
                            .font(ts(13.0, 400.0))
                            .color(pal.text_secondary),
                    ),
            );
        } else if let Some(snap) = &st.snapshot {
            info = info.child(
                text(tf(
                    "securityConfig.lastChecked",
                    &[("time", &format_checked_at(snap.checked_at))],
                ))
                .font(ts(13.0, 400.0))
                .color(pal.text_secondary),
            );
        }
        bar = bar.child(info).child(
            ActionBtn::new(t("securityConfig.refresh"))
                .icon(ic("RefreshCw", 16.0, pal.accent_fg))
                .sm()
                .loading(st.loading)
                .disabled(st.loading)
                .build(s, |s: &mut AppState, _tx: &mut Tx| {
                    start_check(s);
                }),
        );
        root = root.child(bar);

        if let Some(err) = &st.error {
            let err_body = col()
                .w_full()
                .gap(4.0)
                .child(
                    text(t("securityConfig.errorTitle"))
                        .font(ts(14.0, 600.0))
                        .color(pal.red),
                )
                .child(
                    text(err.clone())
                        .font(ts(12.0, 400.0))
                        .color(pal.text_secondary)
                        .wrap()
                        .w_full(),
                );
            root = root.child(liquid_glass_card(err_body, s, GlassCardOpts::default()));
        }

        if let Some(snap) = &st.snapshot {
            if !snap.windows_security_center_available {
                if let Some(reason) = &snap.windows_security_center_reason {
                    let warn_body = row()
                        .w_full()
                        .items_center()
                        .gap(8.0)
                        .child(ic("AlertTriangle", 18.0, pal.yellow))
                        .child(
                            text(reason.clone())
                                .font(ts(13.0, 400.0))
                                .color(pal.text_secondary)
                                .wrap()
                                .grow(1.0),
                        );
                    root = root.child(liquid_glass_card(warn_body, s, GlassCardOpts::default()));
                }
            }
            for p in &snap.providers {
                root = root.child(provider_card(p, s));
            }
            root = root.child(
                text(t("securityConfig.footerNote"))
                    .font(ts(12.0, 400.0))
                    .color(pal.text_muted)
                    .wrap()
                    .w_full(),
            );
        } else if st.loading {
            root = root.child(
                row()
                    .w_full()
                    .py(32.0)
                    .justify_center()
                    .items_center()
                    .gap(12.0)
                    .child(ui::controls::spinner(22.0, pal.accent, st.spin_angle))
                    .child(
                        text(t("securityConfig.checking"))
                            .font(ts(14.0, 400.0))
                            .color(pal.text_secondary),
                    ),
            );
        }
    }

    common::page_shell("security-config-page-scroll", root)
}

pub fn poll(s: &mut AppState, now: f64, tx: &mut Tx) -> bool {
    let mut changed = false;

    if !s.pages.security_config.inited {
        let enabled = api::read_setting::<bool>(SETTING_KEY).unwrap_or(false);
        {
            let st = &mut s.pages.security_config;
            st.inited = true;
            st.enabled = enabled;
            st.last_poll_mono = now;
        }
        if enabled {
            start_check(s);
        }
        changed = true;
    }

    // Pages unmount when leaving; a gap between polls means the user re-entered this page.
    let was_away = {
        let st = &mut s.pages.security_config;
        let away = st.last_poll_mono > 0.0 && now - st.last_poll_mono > 2.0;
        st.last_poll_mono = now;
        away
    };
    if was_away && s.pages.security_config.enabled && !s.pages.security_config.loading {
        let should_refresh = s.pages.security_config.snapshot.is_none()
            || now - s.pages.security_config.last_check_mono >= CACHE_TTL_SEC;
        if should_refresh {
            start_check(s);
            changed = true;
        }
    }

    let tag = s.pages.security_config.active_tag.clone();
    let mut refresh_after_queued = false;
    if !tag.is_empty() {
        if let Some(res) = s.take_query(&tag) {
            let st = &mut s.pages.security_config;
            st.active_tag.clear();
            st.loading = false;
            if st.enabled {
                match res {
                    Ok(v) => match serde_json::from_value::<Snapshot>(v) {
                        Ok(snapshot) => {
                            let age_secs =
                                (unix_now_ms() - snapshot.checked_at).max(0) as f64 / 1000.0;
                            st.last_check_mono = now - age_secs;
                            // 结果可能在离开页面期间才返回；回来时若结果已超过缓存时长，
                            // 不能把它当作刚刚检查的状态，应立刻再查询一次。
                            if was_away && age_secs >= CACHE_TTL_SEC {
                                refresh_after_queued = true;
                            }
                            st.snapshot = Some(snapshot);
                            st.error = None;
                        }
                        Err(e) => {
                            st.last_check_mono = now;
                            st.snapshot = None;
                            st.error = Some(format!("解析安全状态数据失败：{e}"));
                        }
                    },
                    Err(e) => {
                        st.last_check_mono = now;
                        st.snapshot = None;
                        st.error = Some(e);
                    }
                }
            } else {
                st.last_check_mono = now;
            }
            changed = true;
        }
    }
    if refresh_after_queued {
        start_check(s);
        changed = true;
    }

    if s.pages.security_config.loading {
        let st = &mut s.pages.security_config;
        st.spin_angle = (st.spin_angle + 0.14) % std::f32::consts::TAU;
        tx.wake_after(Duration::from_millis(50));
        changed = true;
    }

    changed
}
