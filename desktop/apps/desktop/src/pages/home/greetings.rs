//! 1:1 port of `src/lib/greetings.ts` + `splitEmojiBlock` (HomePage.tsx) + `use-adaptive-text-color.ts`.


use chrono::{Datelike, Timelike};
use rune::Color;

use crate::state::AppState;
use crate::theme::{hex, rgba};

use super::rand_f64;

pub const EASTER_EGG_TEXT: &str = "作者是小南梁awa （出现概率为0.001%）";
pub const EASTER_EGG_PROBABILITY: f64 = 0.00001;

const SLOT_VARIANTS: [(u32, [&str; 3]); 8] = [
    (
        0,
        [
            "还在修仙吗，{{name}}？(￣ω￣)zzz",
            "凌晨了哦，{{name}} 早点睡呀 (。-ω-)zzz",
            "修仙伤身，{{name}} 快睡觉！(ง •̀_•́)ง",
        ],
    ),
    (
        2,
        [
            "夜猫子本猫，{{name}} 快睡啦！(。-ω-)zzz",
            "天快亮了，{{name}} 该休息了 (￣o￣) . z Z",
            "早安还是晚安？{{name}} 该睡了！(￣ω￣)zzz",
        ],
    ),
    (
        5,
        [
            "早上好，{{name}} ٩(◕‿◕｡)۶",
            "早安呀，{{name}}！(๑˃ᴗ˂)ﻭ",
            "太阳出来啦，{{name}} 早安 (｡･ω･｡)ﾉ♡",
        ],
    ),
    (
        9,
        [
            "上午好，{{name}} (≧▽≦)",
            "元气满满的上午，{{name}} 加油鸭 (ง •̀_•́)ง",
            "上午好呀，{{name}} ✧٩(ˊωˋ*)و✧",
        ],
    ),
    (
        12,
        [
            "中午好，{{name}} (｡◕‿◕｡)",
            "午饭时间到，{{name}} 记得吃饭哦 (๑´ㅂ`๑)",
            "中午好呀，{{name}} ～(￣▽￣～)~",
        ],
    ),
    (
        14,
        [
            "下午好，{{name}} (´▽`)ﾉ",
            "下午茶时间，{{name}} 休息一下吧 (・∀・)",
            "下午好呀，{{name}} ٩(๑•̀ω•́๑)۶",
        ],
    ),
    (
        18,
        [
            "晚上好，{{name}} (っ˘ω˘ς)",
            "晚上好呀，{{name}} 🌙 ٩(◕‿◕｡)۶",
            "今晚也要开心哦，{{name}} (・ω< )★",
        ],
    ),
    (
        22,
        [
            "夜深了，{{name}} 记得早点休息~ (￣ω￣)zzz",
            "夜深了，{{name}} 该睡觉啦 (。-ω-)zzz",
            "晚安，{{name}} 明天见~ (๑˘︶˘๑).｡.:*♡",
        ],
    ),
];

const WEEKDAY_MON: [&str; 3] = [
    "新的一周，{{name}} 加油！(ง •̀_•́)ง",
    "周一啦，{{name}} 元气满满！(๑•̀ㅂ•́)و✧",
    "这周也要冲鸭，{{name}} (๑˃ᴗ˂)ﻭ",
];
const WEEKDAY_WED: [&str; 3] = [
    "周三啦，一周过一半，{{name}} 坚持住！(ง •̀_•́)ง",
    "撑过今天，周五还会远吗，{{name}} (´▽`)",
    "周三：距离周末只剩两天！(ﾉ◕ヮ◕)ﾉ*:･ﾟ✧",
];
const WEEKDAY_FRI: [&str; 3] = [
    "周五咯，{{name}}！马上周末啦 (ﾉ◕ヮ◕)ﾉ*:･ﾟ✧",
    "周五万岁，{{name}} (๑˃ᴗ˂)ﻭ",
    "本周余额不足，周末充值成功！ヽ(•‿•)ノ",
];

const WEEKEND_VARIANTS: [&str; 3] = [
    "周末愉快，{{name}}！ヽ(•‿•)ノ",
    "周末好好放松哦，{{name}} (´• ω •`)",
    "假期快乐，{{name}} (ﾉ◕ヮ◕)ﾉ*:･ﾟ✧",
];

const FUN_VARIANTS: [&str; 5] = [
    "今天也要加油鸭，{{name}}！(๑•̀ㅂ•́)و✧",
    "被生活捶打也要开心哦 (´• ω •`)",
    "摸摸头，{{name}} (´• ω •`)",
    "今日宜：开心！忌：不开心 ✧(≖ ◡ ≖✿)",
    "运气守恒，好运会来的，{{name}}！(◕ᴗ◕✿)",
];

const CARE_VARIANTS: [&str; 20] = [
    "今天有没有好好吃饭呀，{{name}}？(｡･ω･｡)ﾉ♡",
    "记得多喝水，{{name}} 要保持水润哦～(๑˃ᴗ˂)ﻭ",
    "今天也要开开心心的，{{name}}！(๑•̀ㅂ•́)و✧",
    "记得早点休息，{{name}} 别熬夜呀 (。-ω-)zzz",
    "少熬夜，{{name}} 身体才是本钱 (ง •̀_•́)ง",
    "工作再忙，{{name}} 也要照顾好自己 (´• ω •`)",
    "久坐记得起来活动活动，{{name}} (๑˃ᴗ˂)ﻭ",
    "屏幕看久了，{{name}} 眺望一下远方吧 (・∀・)",
    "记得给家人打个电话，{{name}} (´▽`)ﾉ",
    "天气多变，{{name}} 记得添衣保暖 (っ˘ω˘ς)",
    "多出去走走，{{name}} 晒晒太阳心情好 (◕ᴗ◕✿)",
    "按时吃饭，{{name}} 规律作息很重要 (๑´ㅂ`๑)",
    "好好照顾自己，{{name}} 你是最棒的 (´• ω •`)",
    "今天也辛苦啦，{{name}} 早点休息 (￣ω￣)zzz",
    "记得吃早餐，{{name}} 一天才有力气 (๑˃ᴗ˂)ﻭ",
    "别太拼了，{{name}} 也要学会放松 (・ω< )★",
    "睡前记得泡个脚，{{name}} 睡得更香 (。-ω-)zzz",
    "周末到了，{{name}} 好好放松一下吧 (ﾉ◕ヮ◕)ﾉ*:･ﾟ✧",
    "今日份的快乐，{{name}} 记得查收～✧(≖ ◡ ≖✿)",
    "天冷了，{{name}} 记得多穿点 (っ˘ω˘ς)",
];

const SOLAR_FESTIVALS: [(u32, u32, &str); 13] = [
    (1, 1, "元旦快乐，{{name}}！新年新气象 🎉 (๑˃ᴗ˂)ﻭ"),
    (2, 14, "情人节快乐，{{name}}！(๑•́ ₃ •̀๑)💕"),
    (3, 8, "女神节快乐，{{name}}！🌸 (｡･ω･｡)ﾉ♡"),
    (3, 12, "植树节快乐，{{name}} 🌱 一起种下好心情！(ง •̀_•́)ง"),
    (4, 1, "愚人节快乐！今天的话都别信哦 {{name}} (๑•̀ㅂ•́)و"),
    (5, 1, "劳动节快乐，{{name}}！辛苦啦 (´• ω •`)💐"),
    (5, 4, "青年节快乐，{{name}}！永远年轻 (◕ᴗ◕✿)"),
    (6, 1, "儿童节快乐，{{name}}！今天你也是小朋友 🍭 (๑˃ᴗ˂)ﻭ"),
    (10, 1, "国庆快乐，{{name}}！🇨🇳 (๑•̀ㅂ•́)و✧"),
    (10, 31, "万圣节快乐，{{name}}！不给糖就捣蛋 🎃 (・ω< )★"),
    (11, 11, "双十一快乐，{{name}}！钱包辛苦了 (´• ω •`)💸"),
    (12, 24, "平安夜快乐，{{name}}！平平安安 🍎 (っ˘ω˘ς)"),
    (12, 25, "圣诞快乐，{{name}}！🎄 (๑˃ᴗ˂)ﻭ"),
];

fn lunar_festival_template(name: &str) -> Option<&'static str> {
    Some(match name {
        "除夕" => "除夕快乐，{{name}}！辞旧迎新 🧨 (ﾉ◕ヮ◕)ﾉ*:･ﾟ✧",
        "春节" => "春节快乐，{{name}}！恭喜发财 🧧 (๑˃ᴗ˂)ﻭ",
        "元宵节" => "元宵节快乐，{{name}}！团团圆圆 🏮 (｡･ω･｡)ﾉ♡",
        "端午节" => "端午安康，{{name}}！记得吃粽子 🐉 (ง •̀_•́)ง",
        "七夕节" => "七夕快乐，{{name}}！💞 (っ˘ω˘ς)",
        "中秋节" => "中秋快乐，{{name}}！月圆人团圆 🌕 (｡◕‿◕｡)",
        _ => return None,
    })
}

fn get_season_prefix(month: u32) -> &'static str {
    if (3..=5).contains(&month) {
        "春风十里，"
    } else if (6..=8).contains(&month) {
        "天气炎热记得补水，"
    } else if (9..=11).contains(&month) {
        "秋高气爽，"
    } else {
        "天冷添衣，"
    }
}

fn get_slot_key(hour: u32) -> u32 {
    match hour {
        0..=1 => 0,
        2..=4 => 2,
        5..=8 => 5,
        9..=11 => 9,
        12..=13 => 12,
        14..=17 => 14,
        18..=21 => 18,
        _ => 22,
    }
}

fn render_template(template: &str, username: &str) -> String {
    if !username.is_empty() {
        return template.replace("{{name}}", username);
    }
    template
        .replace("，{{name}}", "")
        .replace("{{name}}", "")
        .trim()
        .to_string()
}

fn pick_variant(variants: &[&'static str], day: u32, hour: u32, offset: i64) -> &'static str {
    let seed = (day as i64) + (hour as i64) + offset;
    let len = variants.len() as i64;
    let idx = ((seed % len) + len) % len;
    variants[idx as usize]
}

pub fn roll_easter_egg() -> bool {
    rand_f64() < EASTER_EGG_PROBABILITY
}

pub fn compute_greeting(username: &str) -> String {
    if roll_easter_egg() {
        return EASTER_EGG_TEXT.to_string();
    }
    let now = chrono::Local::now();
    get_greeting(
        now.year(),
        now.month(),
        now.day(),
        now.hour(),
        now.weekday().num_days_from_sunday(),
        username,
        0,
    )
}

pub fn get_greeting(
    year: i32,
    month: u32,
    day: u32,
    hour: u32,
    weekday: u32,
    username: &str,
    variant_offset: i64,
) -> String {
    // 1. Solar festivals
    for (m, d, tpl) in SOLAR_FESTIVALS {
        if m == month && d == day {
            return render_template(tpl, username);
        }
    }
    // 2. Lunar festivals (exact lunar-javascript festival rules)
    if let Some(festivals) = lunar_festivals(year, month, day) {
        for name in festivals {
            if let Some(tpl) = lunar_festival_template(name) {
                return render_template(tpl, username);
            }
        }
    }
    // 3. Weekday specials
    if weekday == 0 || weekday == 6 {
        return render_template(
            pick_variant(&WEEKEND_VARIANTS, day, hour, variant_offset),
            username,
        );
    } else if weekday == 1 {
        return render_template(
            pick_variant(&WEEKDAY_MON, day, hour, variant_offset),
            username,
        );
    } else if weekday == 3 {
        return render_template(
            pick_variant(&WEEKDAY_WED, day, hour, variant_offset),
            username,
        );
    } else if weekday == 5 {
        return render_template(
            pick_variant(&WEEKDAY_FRI, day, hour, variant_offset),
            username,
        );
    }

    // 4. Time slot + random care/fun variants
    let season_prefix = get_season_prefix(month);
    if rand_f64() < 0.1 {
        let v = pick_variant(&FUN_VARIANTS, day, hour, variant_offset);
        return format!("{}{}", season_prefix, render_template(v, username));
    }
    if rand_f64() < 0.4 {
        let v = pick_variant(&CARE_VARIANTS, day, hour, variant_offset);
        return render_template(v, username);
    }
    let slot_key = get_slot_key(hour);
    let variants: &[&str] = SLOT_VARIANTS
        .iter()
        .find(|(k, _)| *k == slot_key)
        .map(|(_, v)| &v[..])
        .unwrap_or(&SLOT_VARIANTS[7].1[..3]);
    format!(
        "{}{}",
        season_prefix,
        render_template(pick_variant(variants, day, hour, variant_offset), username)
    )
}

/// Returns `(main, emoji)` splitting the trailing kaomoji block out for nowrap rendering.
pub fn split_emoji_block(text: &str) -> (String, String) {
    let start_chars = ['(', '（', '[', '【', '｟', '〘', '「', '『', '［'];
    let mut best: Option<usize> = None;
    for c in start_chars {
        if let Some(idx) = text.rfind(c) {
            if best.map(|b| idx > b).unwrap_or(true) {
                best = Some(idx);
            }
        }
    }
    match best {
        Some(pos) if pos > 0 => {
            let main = text[..pos].trim_end().to_string();
            let emoji = text[pos..].to_string();
            (main, emoji)
        }
        _ => (text.to_string(), String::new()),
    }
}

// ---- Exact lunar calendar table extracted from `lunar-javascript` (years 1900..=2100), verified 0/6575 mismatch ----

include!("lunar_tables.inc.rs");

fn gregorian_to_jdn(y: i32, m: u32, d: u32) -> i32 {
    let m = m as i32;
    let d = d as i32;
    let a = (14 - m) / 12;
    let yy = y + 4800 - a;
    let mm = m + 12 * a - 3;
    d + (153 * mm + 2) / 5 + 365 * yy + yy / 4 - yy / 100 + yy / 400 - 32045
}

/// Returns `(lunar_year, signed_lunar_month, lunar_day)` (negative month = leap month).
fn solar_to_lunar(y: i32, m: u32, d: u32) -> Option<(i32, i32, i32)> {
    if y < 1900 || y > 2100 {
        return None;
    }
    let j = gregorian_to_jdn(y, m, d);
    if j < LUNAR_YEAR_J0[0] || j >= LUNAR_YEAR_J0[200] {
        return None;
    }
    let idx = LUNAR_YEAR_J0
        .partition_point(|&v| v <= j)
        .saturating_sub(1)
        .min(199);
    let ly = 1900 + idx as i32;
    let mut off = j - LUNAR_YEAR_J0[idx];
    let bits = LUNAR_YEAR_BITS[idx];
    let lm = ((bits >> 12) & 0xF) as i32;
    let ld = if bits & 0x10000 != 0 { 30 } else { 29 };

    let mut seq: Vec<(i32, i32)> = Vec::with_capacity(13);
    for m2 in 1..=12i32 {
        let days = if bits & (1 << (m2 - 1)) != 0 { 30 } else { 29 };
        seq.push((m2, days));
        if lm > 0 && m2 == lm {
            seq.push((-lm, ld));
        }
    }
    for (m2, cnt) in seq {
        if off < cnt {
            return Some((ly, m2, off + 1));
        }
        off -= cnt;
    }
    None
}

fn lunar_festivals(y: i32, m: u32, d: u32) -> Option<Vec<&'static str>> {
    let (ly, lmonth, lday) = solar_to_lunar(y, m, d)?;
    let mut out: Vec<&'static str> = Vec::new();
    if lmonth > 0 {
        match (lmonth, lday) {
            (1, 1) => out.push("春节"),
            (1, 15) => out.push("元宵节"),
            (5, 5) => out.push("端午节"),
            (7, 7) => out.push("七夕节"),
            (8, 15) => out.push("中秋节"),
            _ => {}
        }
    }
    if lmonth.abs() == 12 && lday >= 29 {
        if let Some(next_date) =
            chrono::NaiveDate::from_ymd_opt(y, m, d).and_then(|nd| nd.succ_opt())
        {
            if let Some((next_ly, _, _)) =
                solar_to_lunar(next_date.year(), next_date.month(), next_date.day())
            {
                if next_ly != ly {
                    out.push("除夕");
                }
            }
        }
    }
    Some(out)
}

// ---- Adaptive text color (`use-adaptive-text-color.ts`) ----

pub struct AdaptiveTextColor {
    pub text: Color,
    pub shadow_dx: f32,
    pub shadow_dy: f32,
    pub shadow_blur: f32,
    pub shadow_color: Color,
}

fn pick_color(mode_luma: Option<f32>) -> AdaptiveTextColor {
    let dark = mode_luma.map(|l| l > 0.5).unwrap_or(false);
    if dark {
        AdaptiveTextColor {
            text: hex(0x141414),
            shadow_dx: 0.0,
            shadow_dy: 1.0,
            shadow_blur: 2.0,
            shadow_color: rgba(255, 255, 255, 0.22),
        }
    } else {
        AdaptiveTextColor {
            text: hex(0xFFFFFF),
            shadow_dx: 0.0,
            shadow_dy: 2.0,
            shadow_blur: 6.0,
            shadow_color: rgba(0, 0, 0, 0.45),
        }
    }
}

pub fn adaptive_text_color(s: &AppState) -> AdaptiveTextColor {
    let theme_luma = if s.dark { 0.02 } else { 0.97 };
    pick_color(Some(crate::shell::background_luma().unwrap_or(theme_luma)))
}
