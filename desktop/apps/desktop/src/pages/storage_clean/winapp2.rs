//! Port of `src/config/winapp2-names.ts` (`localizeWinapp2Name`).
//! Tables live in `winapp2_data.rs` (generated from the TS source, never hand-copied).

use std::collections::HashMap;
use std::sync::OnceLock;

use super::winapp2_data::{BRANDS, EXACT, GLOSSARY, SORTED_TAILS};

fn exact_map() -> &'static HashMap<&'static str, (&'static str, &'static str)> {
    static M: OnceLock<HashMap<&'static str, (&'static str, &'static str)>> = OnceLock::new();
    M.get_or_init(|| EXACT.iter().map(|(k, zh, tw)| (*k, (*zh, *tw))).collect())
}

fn glossary_map() -> &'static HashMap<&'static str, &'static str> {
    static M: OnceLock<HashMap<&'static str, &'static str>> = OnceLock::new();
    M.get_or_init(|| GLOSSARY.iter().map(|(k, v)| (*k, *v)).collect())
}

fn pick(zh: &str, tw: &str, is_tw: bool) -> String {
    if is_tw && !tw.is_empty() {
        tw.to_string()
    } else {
        zh.to_string()
    }
}

fn is_cjk(c: char) -> bool {
    ('\u{4e00}'..='\u{9fff}').contains(&c)
}

fn join_pieces(pieces: &[String]) -> String {
    let mut out = String::new();
    let mut last = String::new();
    for piece in pieces {
        if piece.is_empty() || *piece == last {
            continue;
        }
        last = piece.clone();
        if out.is_empty() {
            out.push_str(piece);
            continue;
        }
        let out_last_cjk = out.chars().next_back().map(is_cjk).unwrap_or(false);
        let piece_first_cjk = piece.chars().next().map(is_cjk).unwrap_or(false);
        if !(out_last_cjk && piece_first_cjk) {
            out.push(' ');
        }
        out.push_str(piece);
    }
    out
}

fn translate_by_glossary(text: &str) -> (String, usize) {
    let words: Vec<&str> = text.split_whitespace().collect();
    let map = glossary_map();
    let mut pieces: Vec<String> = Vec::new();
    let mut i = 0usize;
    let mut hits = 0usize;
    while i < words.len() {
        let mut matched = false;
        let max_len = 4usize.min(words.len() - i);
        for len in (1..=max_len).rev() {
            let phrase = words[i..i + len].join(" ").to_lowercase();
            if let Some(zh) = map.get(phrase.as_str()) {
                pieces.push((*zh).to_string());
                i += len;
                hits += 1;
                matched = true;
                break;
            }
        }
        if !matched {
            pieces.push(words[i].to_string());
            i += 1;
        }
    }
    (join_pieces(&pieces), hits)
}

fn split_brand<'a>(raw: &'a str) -> (&'a str, &'a str) {
    let lower = raw.to_lowercase();
    let mut best: &'static str = "";
    for &brand in BRANDS {
        let bl = brand.to_lowercase();
        if lower == bl {
            return (brand, "");
        }
        if lower.starts_with(&(bl.clone() + " ")) && brand.len() > best.len() {
            best = brand;
        }
    }
    if best.is_empty() {
        return ("", raw);
    }
    let brand = raw.get(..best.len()).unwrap_or(best);
    let rest = raw.get(best.len() + 1..).unwrap_or("");
    (brand, rest)
}

pub fn localize_winapp2_name(raw: &str, lang: &str) -> String {
    if raw.is_empty() {
        return raw.to_string();
    }
    let lower_lang = lang.to_lowercase();
    if !lower_lang.starts_with("zh") {
        return raw.to_string();
    }
    let is_tw = lower_lang.starts_with("zh-tw") || lower_lang.starts_with("zh-hant");

    // 1) Exact full-string entry
    if let Some((zh, tw)) = exact_map().get(raw) {
        return pick(zh, tw, is_tw);
    }

    // 2) Tail phrase (longest first, keeps product prefix)
    let lower = raw.to_lowercase();
    for &(en, zh, tw) in SORTED_TAILS {
        let suffix = en.to_lowercase();
        if lower == suffix {
            return pick(zh, tw, is_tw);
        }
        let spaced = format!(" {suffix}");
        if lower.ends_with(&spaced) {
            let prefix = raw
                .get(..raw.len().saturating_sub(en.len()))
                .unwrap_or("")
                .trim();
            let t = pick(zh, tw, is_tw);
            return if prefix.is_empty() {
                t
            } else {
                format!("{prefix} {t}")
            };
        }
    }

    // 3) Brand prefix + glossary word-by-word translation
    let (brand, rest) = split_brand(raw);
    if !rest.is_empty() {
        let (out, hits) = translate_by_glossary(rest);
        if hits > 0 {
            return if !brand.is_empty() { format!("{brand} {out}") } else { out };
        }
        return raw.to_string();
    }
    let (out, hits) = translate_by_glossary(raw);
    if hits > 0 {
        out
    } else {
        raw.to_string()
    }
}
