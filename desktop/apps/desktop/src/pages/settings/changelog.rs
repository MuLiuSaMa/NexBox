//! Port of `src/lib/changelog.ts`, `fetchAllReleases` (`src/lib/update-checker.ts`) and
//! `src/components/ui/all-changelog-modal.tsx` (owned exclusively inside pages/settings).

use std::collections::HashSet;
use std::time::Duration;

use rune::{col, el, icon, row, text, Color, Cx, El, ScrollSpec, Transition, Tx};

use crate::state::AppState;
use crate::theme::{hex, rgba, ts, ts_lh};
use crate::icons;

use super::common as c;

const GITCODE_READ_TOKEN: &str = "WmAt3-nHJiYGKrCby8bGajtw";

#[derive(Clone, Debug)]
pub struct ChangelogSection {
    pub category: &'static str,
    pub items: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct ParsedRelease {
    pub tag: String,
    pub version: String,
    pub published_at: String,
    pub sections: Vec<ChangelogSection>,
}

pub struct ChangelogState {
    pub is_open: bool,
    pub loading: bool,
    pub error: bool,
    pub releases: Vec<ParsedRelease>,
    pub selected_tag: String,
    pub request_id: u64,
}

impl Default for ChangelogState {
    fn default() -> Self {
        Self {
            is_open: false,
            loading: false,
            error: false,
            releases: Vec::new(),
            selected_tag: String::new(),
            request_id: 0,
        }
    }
}

// ─── Category resolution & parser (`src/lib/changelog.ts`) ───────────────────

const CATEGORY_ORDER: [&str; 5] = ["added", "fixed", "improved", "changed", "other"];

fn tag_to_category(key: &str) -> Option<&'static str> {
    match key {
        "新增" | "新功能" | "added" | "add" | "new" | "feature" => Some("added"),
        "修复" | "修正" | "fix" | "fixed" | "bug" => Some("fixed"),
        "优化" | "增强" | "升级" | "调整" | "改进" | "improve" | "improved" | "optimization" | "optimize" => Some("improved"),
        "修改" | "更改" | "变更" | "change" | "changed" => Some("changed"),
        "其他" | "other" | "misc" => Some("other"),
        _ => None,
    }
}

fn cat_index(cat: &str) -> usize {
    CATEGORY_ORDER.iter().position(|c| *c == cat).unwrap_or(4)
}

fn resolve_category(raw_tag: &str) -> &'static str {
    tag_to_category(&raw_tag.trim().to_lowercase()).unwrap_or("other")
}

fn infer_category_from_item(text: &str) -> &'static str {
    let item = text.trim();
    for p in ["新增", "新功能", "增加"] {
        if item.starts_with(p) { return "added"; }
    }
    for p in ["修复", "修正", "解决"] {
        if item.starts_with(p) { return "fixed"; }
    }
    for p in ["优化", "增强", "升级", "调整", "改进", "提高"] {
        if item.starts_with(p) { return "improved"; }
    }
    for p in ["修改", "更改", "变更"] {
        if item.starts_with(p) { return "changed"; }
    }
    "other"
}

fn push_clean_item(buckets: &mut [Vec<String>; 5], cat: &str, raw_item: &str) {
    let stripped = raw_item.trim_start_matches(|ch: char| ch.is_whitespace() || matches!(ch, '-' | '*' | '•' | '·'));
    let item = stripped.trim();
    if !item.is_empty() {
        buckets[cat_index(cat)].push(item.to_string());
    }
}

fn match_list_item(line: &str) -> Option<&str> {
    let mut cs = line.chars();
    let first = cs.next()?;
    if matches!(first, '-' | '*' | '•' | '·') {
        let rest = line[first.len_utf8()..].trim_start();
        return if rest.is_empty() { None } else { Some(rest) };
    }
    if first.is_ascii_digit() {
        let bytes = line.as_bytes();
        let mut i = 0;
        while i < bytes.len() && bytes[i].is_ascii_digit() {
            i += 1;
        }
        let rest = &line[i..];
        let rest_trim = rest.trim_start();
        let mut cs2 = rest_trim.chars();
        if let Some(sep) = cs2.next() {
            if matches!(sep, '.' | '、' | '．' | ')' | '）') {
                let body = rest_trim[sep.len_utf8()..].trim_start();
                if !body.is_empty() {
                    return Some(body);
                }
            }
        }
    }
    None
}

pub(crate) fn parse_changelog_body(body: &str) -> Vec<ChangelogSection> {
    let text = body.replace("\r\n", "\n").replace('\r', "\n");
    let text = text.trim();
    if text.is_empty() {
        return Vec::new();
    }

    let mut buckets: [Vec<String>; 5] = Default::default();
    let mut current_cat: Option<&'static str> = None;
    let mut notice_buf: Vec<String> = Vec::new();

    let flush_notice = |buckets: &mut [Vec<String>; 5], notice_buf: &mut Vec<String>| {
        if !notice_buf.is_empty() {
            let joined = notice_buf.join("\n");
            push_clean_item(buckets, "other", &joined);
            notice_buf.clear();
        }
    };

    for raw_line in text.split('\n') {
        let line = raw_line.trim();
        if line.is_empty() {
            flush_notice(&mut buckets, &mut notice_buf);
            continue;
        }

        // 1) 【标签】内容
        if let Some(after_open) = line.strip_prefix('【') {
            if let Some(close_idx) = after_open.find('】') {
                let raw_tag = &after_open[..close_idx];
                if !raw_tag.is_empty() {
                    flush_notice(&mut buckets, &mut notice_buf);
                    let cat = resolve_category(raw_tag);
                    current_cat = Some(cat);
                    let rest = after_open[close_idx + '】'.len_utf8()..].trim_start();
                    if !rest.trim().is_empty() {
                        push_clean_item(&mut buckets, cat, rest);
                    }
                    continue;
                }
            }
        }

        // 2) 分段标题：新增： / 修复 / ...
        {
            let mut cand = line.trim_end();
            if let Some(stripped) = cand.strip_suffix(':').or_else(|| cand.strip_suffix('：')) {
                cand = stripped.trim_end();
            }
            let nchars = cand.chars().count();
            if (1..=6).contains(&nchars) && !cand.contains(':') && !cand.contains('：') {
                if let Some(cat) = tag_to_category(&cand.to_lowercase()) {
                    flush_notice(&mut buckets, &mut notice_buf);
                    current_cat = Some(cat);
                    continue;
                }
            }
        }

        // 3) 编号 / 项目符号条目
        if let Some(item_text) = match_list_item(line) {
            flush_notice(&mut buckets, &mut notice_buf);
            let cat = current_cat.unwrap_or_else(|| infer_category_from_item(item_text));
            push_clean_item(&mut buckets, cat, item_text);
            continue;
        }

        // 4) 普通文本行
        if let Some(cat) = current_cat {
            push_clean_item(&mut buckets, cat, line);
        } else {
            notice_buf.push(line.to_string());
        }
    }
    flush_notice(&mut buckets, &mut notice_buf);

    let mut sections = Vec::new();
    for (i, items) in buckets.into_iter().enumerate() {
        if !items.is_empty() {
            sections.push(ChangelogSection { category: CATEGORY_ORDER[i], items });
        }
    }
    sections
}

fn parse_int_prefix(s: &str) -> i64 {
    let t = s.trim_start();
    let mut end = 0;
    let bytes = t.as_bytes();
    if bytes.first() == Some(&b'+') || bytes.first() == Some(&b'-') {
        end = 1;
    }
    let digit_start = end;
    while end < bytes.len() && bytes[end].is_ascii_digit() {
        end += 1;
    }
    if end == digit_start {
        0
    } else {
        t[..end].parse::<i64>().unwrap_or(0)
    }
}

fn version_nums(tag: &str) -> Vec<i64> {
    let clean = tag.strip_prefix('v').or_else(|| tag.strip_prefix('V')).unwrap_or(tag);
    clean
        .split(|ch: char| matches!(ch, '.' | '-' | '+' | '_'))
        .map(parse_int_prefix)
        .collect()
}

/// Descending comparison for `sort((a, b) => compareVersionTags(a.tag, b.tag))` (newest first).
fn compare_version_desc(a: &str, b: &str) -> std::cmp::Ordering {
    let pa = version_nums(a);
    let pb = version_nums(b);
    let len = pa.len().max(pb.len());
    for i in 0..len {
        let va = pa.get(i).copied().unwrap_or(0);
        let vb = pb.get(i).copied().unwrap_or(0);
        if va != vb {
            return vb.cmp(&va);
        }
    }
    std::cmp::Ordering::Equal
}

pub(crate) fn compare_versions_newer(current: &str, latest: &str) -> bool {
    // `compareVersions(current, latest)` in update-checker.ts: true if latest > current.
    let c = version_nums(current);
    let l = version_nums(latest);
    let len = c.len().max(l.len());
    for i in 0..len {
        let cv = c.get(i).copied().unwrap_or(0);
        let lv = l.get(i).copied().unwrap_or(0);
        if lv > cv { return true; }
        if lv < cv { return false; }
    }
    false
}

fn build_changelog_releases(raw_items: &[serde_json::Value]) -> Vec<ParsedRelease> {
    let mut list: Vec<ParsedRelease> = raw_items
        .iter()
        .filter_map(|r| {
            let tag = r.get("tag_name")?.as_str()?.trim().to_string();
            if tag.is_empty() { return None; }
            let version = tag.strip_prefix('v').or_else(|| tag.strip_prefix('V')).unwrap_or(&tag).to_string();
            let published_at = r.get("published_at").and_then(|x| x.as_str()).filter(|s| !s.is_empty())
                .or_else(|| r.get("created_at").and_then(|x| x.as_str()))
                .unwrap_or("")
                .to_string();
            let body = r.get("body").and_then(|x| x.as_str()).unwrap_or("");
            Some(ParsedRelease { tag, version, published_at, sections: parse_changelog_body(body) })
        })
        .collect();

    list.sort_by(|a, b| {
        let by_v = compare_version_desc(&a.tag, &b.tag);
        if by_v != std::cmp::Ordering::Equal { return by_v; }
        b.published_at.cmp(&a.published_at)
    });
    list
}

pub(crate) fn format_release_date(iso: &str, locale: &str) -> String {
    if iso.is_empty() {
        return String::new();
    }
    use chrono::{Datelike, Local, TimeZone};
    let (y, m, d) = if let Ok(dt) = chrono::DateTime::parse_from_rfc3339(iso) {
        let ldt = dt.with_timezone(&Local);
        (ldt.year(), ldt.month(), ldt.day())
    } else if iso.len() >= 10 {
        if let Ok(nd) = chrono::NaiveDate::parse_from_str(&iso[..10], "%Y-%m-%d") {
            let ldt = Local.from_local_datetime(&nd.and_hms_opt(0, 0, 0).unwrap()).single();
            match ldt {
                Some(t) => (t.year(), t.month(), t.day()),
                None => (nd.year(), nd.month(), nd.day()),
            }
        } else {
            return iso.chars().take(10).collect();
        }
    } else {
        return iso.to_string();
    };
    let y = y as u32;
    match locale {
        "en" => format!("{m:02}/{d:02}/{y}"),
        "de" => format!("{d:02}.{m:02}.{y}"),
        "fr" => format!("{d:02}/{m:02}/{y}"),
        _ => format!("{y}/{m:02}/{d:02}"),
    }
}

// ─── fetchAllReleases (`src/lib/update-checker.ts`) ─────────────────────────

fn http_client() -> reqwest::Client {
    reqwest::Client::builder()
        .user_agent("Mozilla/5.0 (Windows NT 10.0; Win64; x64) NexBox")
        .timeout(Duration::from_secs(15))
        .build()
        .unwrap_or_default()
}

fn is_meaningful_tag_message(message: &str) -> bool {
    let text = message.replace('\r', "");
    let trimmed = text.trim();
    if trimmed.is_empty() {
        return false;
    }
    // JS: !/^[\d\s\p{P}\p{S}]+$/u.test(text)
    let all_trivial = trimmed.chars().all(|ch| {
        ch.is_numeric() || ch.is_whitespace() || is_punct_or_symbol(ch)
    });
    !all_trivial
}

fn is_punct_or_symbol(ch: char) -> bool {
    if ch.is_ascii_punctuation() {
        return true;
    }
    matches!(
        ch,
        '，' | '。' | '、' | '；' | '：' | '？' | '！' | '…' | '—' | '～' | '·' | '•' | '《' | '》' | '〈' | '〉'
            | '（' | '）' | '【' | '】' | '「' | '」' | '『' | '』' | '〔' | '〕' | '〝' | '〞' | '＋' | '－' | '＝' | '％'
            | '¥' | '€' | '£' | '©' | '®' | '™' | '°' | '±' | '×' | '÷' | '≠' | '≤' | '≥' | '✓' | '✔' | '★' | '☆' | '❤'
    )
}

async fn fetch_release_list(client: &reqwest::Client, url: &str, with_auth: bool) -> Vec<serde_json::Value> {
    let mut req = client.get(url).header("Content-Type", "application/json");
    if with_auth {
        req = req.header("Authorization", format!("Bearer {GITCODE_READ_TOKEN}"));
    }
    match req.send().await {
        Ok(resp) if resp.status().is_success() => {
            match resp.json::<serde_json::Value>().await {
                Ok(serde_json::Value::Array(arr)) => arr,
                _ => Vec::new(),
            }
        }
        _ => Vec::new(),
    }
}

async fn fetch_gitee_tags(client: &reqwest::Client) -> Vec<serde_json::Value> {
    let mut releases = Vec::new();
    for page in 1..=5 {
        let url = format!("https://gitee.com/api/v5/repos/muliuawa/nexbox/tags?per_page=100&page={page}");
        let Ok(resp) = client.get(&url).send().await else { break };
        if !resp.status().is_success() { break; }
        let Ok(serde_json::Value::Array(data)) = resp.json::<serde_json::Value>().await else { break };
        if data.is_empty() { break; }
        let count = data.len();
        for tag in data {
            let tag_name = tag.get("name").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
            let message = tag.get("message").and_then(|x| x.as_str()).unwrap_or("");
            if tag_name.is_empty() || !is_meaningful_tag_message(message) {
                continue;
            }
            let date = tag.get("commit").and_then(|c| c.get("date")).and_then(|d| d.as_str()).unwrap_or("").to_string();
            releases.push(serde_json::json!({
                "tag_name": tag_name,
                "name": format!("NexBox {tag_name}"),
                "body": message,
                "published_at": date,
                "created_at": date,
            }));
        }
        if count < 100 { break; }
    }
    releases
}

pub(crate) fn load_releases(st: &mut ChangelogState) {
    st.loading = true;
    st.error = false;
    st.request_id += 1;
    let req_id = st.request_id;

    c::spawn_bg(async move {
        let client = http_client();
        let atomgit_url = "https://api.atomgit.com/api/v5/repos/MuLiuSaMa/NexBox/releases?per_page=100&page=1";
        let gitee_url = "https://gitee.com/api/v5/repos/muliuawa/nexbox/releases?per_page=100&page=1";

        let (from_atomgit, from_gitee, from_tags) = tokio::join!(
            fetch_release_list(&client, atomgit_url, true),
            fetch_release_list(&client, gitee_url, false),
            fetch_gitee_tags(&client),
        );

        let mut seen: HashSet<String> = HashSet::new();
        let mut merged: Vec<serde_json::Value> = Vec::new();
        for list in [from_atomgit, from_gitee, from_tags] {
            for r in list {
                let tag = r.get("tag_name").and_then(|x| x.as_str()).unwrap_or("").trim().to_string();
                let key = tag.strip_prefix('v').or_else(|| tag.strip_prefix('V')).unwrap_or(&tag).to_lowercase();
                if key.is_empty() || seen.contains(&key) {
                    continue;
                }
                seen.insert(key);
                merged.push(r);
            }
        }
        let _ = req_id;
        ("settings.changelog.loaded".to_string(), serde_json::Value::Array(merged))
    });
}

pub(crate) fn poll(s: &mut AppState, tx: &mut Tx) -> bool {
    let mut changed = false;
    {
        let st = &mut s.pages.settings.about.changelog;
        if st.is_open && st.releases.is_empty() && !st.loading && !st.error {
            load_releases(st);
            changed = true;
        }
    }
    for (tag, v) in c::drain_inbox_prefix("settings.changelog.") {
        if tag == "settings.changelog.loaded" {
            let raw = v.as_array().cloned().unwrap_or_default();
            let parsed = build_changelog_releases(&raw);
            let st = &mut s.pages.settings.about.changelog;
            st.loading = false;
            if parsed.is_empty() {
                st.releases.clear();
                st.error = true;
            } else {
                let keep = st.releases.iter().any(|r| r.tag == st.selected_tag)
                    && parsed.iter().any(|r| r.tag == st.selected_tag);
                let prev = st.selected_tag.clone();
                st.releases = parsed;
                st.selected_tag = if keep { prev } else { st.releases[0].tag.clone() };
                st.error = false;
            }
            changed = true;
        }
    }

    if s.pages.settings.about.changelog.is_open && s.pages.settings.about.changelog.loading {
        tx.wake_at_unix(c::unix_ms_now() + 60);
        changed = true;
    }
    changed
}

fn category_meta(cat: &str) -> (&'static rune::Icon, Color, String) {
    match cat {
        "added" => (&icons::LuPlus, hex(0x22C55E), c::t("settings.aboutSettings.changelogModal.categories.added")),
        "fixed" => (&icons::LuWrench, hex(0xEF4444), c::t("settings.aboutSettings.changelogModal.categories.fixed")),
        "improved" => (&icons::LuTrendingUp, hex(0x3B82F6), c::t("settings.aboutSettings.changelogModal.categories.improved")),
        "changed" => (&icons::LuPencil, hex(0xF59E0B), c::t("settings.aboutSettings.changelogModal.categories.changed")),
        _ => (&icons::LuInfo, hex(0x8B5CF6), c::t("settings.aboutSettings.changelogModal.categories.other")),
    }
}

fn section_card(section: &ChangelogSection, dark: bool) -> El {
    let (ic, meta_color, label) = category_meta(section.category);
    let border_c = if dark { hex(0x2B2B2B) } else { hex(0xE2E8F0) };
    let label_c = if dark { hex(0xF3F4F6) } else { hex(0x2D3748) };
    let card_bg = if dark { hex(0x1B1B1B) } else { hex(0xF7FAFC) };

    let header = col().w_full()
        .child(
            row()
                .w_full()
                .px(16.0)
                .py(10.0)
                .items_center()
                .gap(8.0)
                .fill(meta_color.alpha(0.05))
                .child(
                    row()
                        .size(24.0, 24.0)
                        .radius(12.0)
                        .continuous_corners()
                        .center()
                        .fill(meta_color.alpha(0.12))
                        .shrink()
                        .child(icon(ic, 14.0).color(meta_color)),
                )
                .child(text(label).font(ts(14.0, 700.0)).color(label_c))
                .child(
                    row()
                        .px(6.0)
                        .py(1.0)
                        .radius(4.0)
                        .fill(meta_color.alpha(0.12))
                        .child(text(section.items.len().to_string()).font(ts(10.0, 600.0)).color(meta_color)),
                ),
        )
        .child(el().w_full().h(1.0).fill(border_c));

    let mut list = col().w_full().px(16.0).py(12.0).gap(8.0);
    for item in &section.items {
        list = list.child(
            row()
                .w_full()
                .items_start()
                .gap(10.0)
                .child(el().size(5.0, 5.0).radius(999.0).fill(meta_color).mt(7.0).shrink())
                .child(text(item.clone()).font(ts_lh(14.0, 400.0, 22.4)).color(label_c).wrap().w_full().grow(1.0)),
        );
    }

    col()
        .w_full()
        .radius(32.0)
        .continuous_corners()
        .clip_rounded(32.0)
        .border(1.0, border_c)
        .fill(card_bg)
        .child(header)
        .child(list)
}

pub(crate) fn overlay(s: &AppState, cx: &mut Cx<AppState>) -> Option<El> {
    let st = &s.pages.settings.about.changelog;
    if !st.is_open {
        return None;
    }
    if st.loading && st.releases.is_empty() {
        c::keep_spinning(cx);
    }

    let pal = s.pal();
    let dark = pal.dark;
    let accent = s.accent;
    let modal_bg = if dark { hex(0x171717) } else { hex(0xFFFFFF) };
    let label_c = if dark { hex(0xFFFFFF) } else { hex(0x2D3748) };
    let sub_c = if dark { hex(0x9CA3AF) } else { hex(0x718096) };
    let border_c = if dark { hex(0x2D2D2D) } else { hex(0xE2E8F0) };
    let hover_bg = if dark { rgba(255, 255, 255, 0.05) } else { hex(0xF3F4F6) };

    let on_close = |s: &mut AppState, _tx: &mut Tx| {
        s.pages.settings.about.changelog.is_open = false;
    };

    let mut title_col = col().gap(0.0).child(
        text(c::t("settings.aboutSettings.changelogModal.title")).font(ts(18.0, 700.0)).color(label_c),
    );
    if !st.loading && !st.releases.is_empty() {
        title_col = title_col.child(text(c::trf(
            "settings.aboutSettings.changelogModal.subtitle",
            "共 {{count}} 个版本",
            &[("count", &st.releases.len().to_string())],
        )).font(ts(12.0, 400.0)).color(sub_c));
    }

    let header = row()
        .w_full()
        .px(24.0)
        .py(16.0)
        .items_center()
        .justify_between()
        .child(
            row()
                .items_center()
                .gap(10.0)
                .child(
                    row()
                        .size(32.0, 32.0)
                        .radius(16.0)
                        .continuous_corners()
                        .center()
                        .fill(accent.alpha(0.1))
                        .child(icon(&icons::LuHistory, 18.0).color(accent)),
                )
                .child(title_col),
        )
        .child(
            row()
                .size(32.0, 32.0)
                .radius(12.0)
                .center()
                .fill(Color::TRANSPARENT)
                .hover(hover_bg)
                .on_press(|s: &mut AppState, _tx: &mut Tx| s.pages.settings.about.changelog.is_open = false)
                .child(icon(&icons::X, 18.0).color(label_c)),
        );

    let selected = st.releases.iter().find(|r| r.tag == st.selected_tag).or_else(|| st.releases.first());

    let body = if st.loading && st.releases.is_empty() {
        col()
            .w_full()
            .py(64.0)
            .items_center()
            .gap(12.0)
            .child(c::loading_spinner(32.0, accent))
            .child(text(c::t("settings.aboutSettings.changelogModal.loading")).font(ts(14.0, 400.0)).color(sub_c))
    } else if st.error && st.releases.is_empty() {
        col()
            .w_full()
            .py(64.0)
            .items_center()
            .gap(16.0)
            .child(text(c::t("settings.aboutSettings.changelogModal.error")).font(ts(14.0, 400.0)).color(sub_c))
            .child(
                c::BtnBuilder::new(&c::t("settings.aboutSettings.changelogModal.retry"), c::BtnKind::AccentSolid, "sm")
                    .radius(16.0)
                    .icon(icon(&icons::LuRefreshCw, 14.0).color(c::contrast_color_for(accent)))
                    .build(s, |s: &mut AppState, _tx: &mut Tx| {
                        load_releases(&mut s.pages.settings.about.changelog);
                    }),
            )
    } else if let Some(rel) = selected {
        // Left release list
        let mut left_items = col().w_full().py(8.0);
        let lang = crate::i18n::current_lang();
        for (index, r) in st.releases.iter().enumerate() {
            let is_sel = r.tag == rel.tag;
            let tag_clone = r.tag.clone();
            let bg = if is_sel { accent.alpha(0.08) } else { Color::TRANSPARENT };
            let row_hover = if is_sel { accent.alpha(0.12) } else { hover_bg };

            let content = col()
                .w_full()
                .px(16.0)
                .py(10.0)
                .child(
                    row()
                        .items_center()
                        .gap(8.0)
                        .child(
                            text(format!("v{}", r.version))
                                .font(ts(14.0, if is_sel { 700.0 } else { 500.0 }))
                                .color(if is_sel { accent } else { label_c })
                                .truncate(),
                        )
                        .child(if index == 0 {
                            c::pill_badge(&c::t("settings.aboutSettings.changelogModal.latest"), accent.alpha(0.12), accent, 10.0, 6.0)
                        } else {
                            rune::el()
                        }),
                )
                .child(text(format_release_date(&r.published_at, &lang)).font(ts(12.0, 400.0)).color(sub_c).mt(2.0));

            let mut item_wrap = el()
                .w_full()
                .fill(bg)
                .hover(row_hover)
                .on_press(move |s: &mut AppState, _tx: &mut Tx| {
                    s.pages.settings.about.changelog.selected_tag = tag_clone.clone();
                })
                .child(content);

            if is_sel {
                item_wrap = item_wrap.child(
                    el()
                        .w(3.0)
                        .h(26.0)
                        .radius(999.0)
                        .fill(accent)
                        .pin(Some(0.0), Some(14.0), None, None)
                        .inert(),
                );
            }
            left_items = left_items.child(item_wrap);
        }

        // React `h="min(64vh, 560px)"`: resolve one explicit point height instead of percent max-h + h_full.
        let (_, win_h) = cx.window_size();
        let body_h = (win_h * 0.64).min(560.0);

        let left_col = col()
            .w(210.0)
            .h(body_h)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(left_items);

        let mut right_inner = col().w_full().padding(20.0).gap(16.0)
            .child(
                col().w_full().gap(4.0)
                    .child(text(format!("v{}", rel.version)).font(ts(20.0, 700.0)).color(label_c))
                    .child(
                        row()
                            .items_center()
                            .gap(6.0)
                            .mt(4.0)
                            .child(icon(&icons::LuClock, 13.0).color(sub_c))
                            .child(text(c::trf(
                                "settings.aboutSettings.changelogModal.publishedAt",
                                "发布于 {{date}}",
                                &[("date", &format_release_date(&rel.published_at, &lang))],
                            )).font(ts(12.0, 400.0)).color(sub_c)),
                    ),
            );

        if rel.sections.is_empty() {
            right_inner = right_inner.child(
                col().w_full().py(40.0).center().child(
                    text(c::t("settings.aboutSettings.changelogModal.noBody")).font(ts(14.0, 400.0)).color(sub_c),
                ),
            );
        } else {
            for sec in &rel.sections {
                right_inner = right_inner.child(section_card(sec, dark));
            }
        }

        let right_col = col()
            .grow(1.0)
            .min_w(0.0)
            .h(body_h)
            .scroll(ScrollSpec { stick_bottom: false })
            .child(right_inner);

        row()
            .w_full()
            .h(body_h)
            .child(left_col)
            .child(el().w(1.0).h(body_h).fill(border_c))
            .child(right_col)
    } else {
        col().w_full().py(64.0).items_center().child(
            text(c::t("settings.aboutSettings.changelogModal.noBody")).font(ts(14.0, 400.0)).color(sub_c),
        )
    };

    let card = col()
        .w(896.0)
        .max_w_frac(0.94)
        .max_h_frac(0.88)
        .radius(48.0)
        .continuous_corners()
        .clip_rounded(48.0)
        .fill(modal_bg)
        .box_shadow(rune::Shadow { x: 0.0, y: 24.0, blur: 60.0, spread: 0.0, color: rgba(0, 0, 0, 0.35), inset: false })
        .transition(Transition::opacity())
        .modal_tx(true, on_close)
        .raise()
        .escape_band(rune::EscapeBand::MODAL)
        .child(header)
        .child(el().w_full().h(1.0).fill(border_c))
        .child(body);

    let scrim = el()
        .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
        .fill(rgba(0, 0, 0, 0.48))
        .inert();

    let layer = col().pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0)).w_full().h_full().center().child(card);

    Some(crate::ui::portal_modal(
        col()
            .pin(Some(0.0), Some(0.0), Some(0.0), Some(0.0))
            .w_full()
            .h_full()
            .child(scrim)
            .child(layer)
            .raise(),
    ))
}
