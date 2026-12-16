//! Shared helpers for `ui-tests-batch-77` (std, regex and serde_json only).

use regex::Regex;
use std::fs;
use std::path::PathBuf;

pub const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

pub fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let root = PathBuf::from(manifest).join("../..");
        if root.join("botui/ui/suite").is_dir() {
            return root;
        }
    }
    let mut current = match std::env::current_dir() {
        Ok(path) => path,
        Err(_) => PathBuf::from("."),
    };
    loop {
        if current.join("botui/ui/suite").is_dir() {
            return current;
        }
        match current.parent() {
            Some(parent) => current = parent.to_path_buf(),
            None => break,
        }
    }
    PathBuf::from(".")
}

pub fn read(rel: &str) -> String {
    let path = repo_root().join(rel);
    match fs::read_to_string(&path) {
        Ok(text) => text,
        Err(error) => {
            assert!(false, "cannot read {}: {error}", path.display());
            String::new()
        }
    }
}

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn matches(text: &str, pattern: &str) -> bool {
    match Regex::new(pattern) {
        Ok(re) => re.is_match(text),
        Err(error) => {
            assert!(false, "invalid regex {pattern:?}: {error}");
            false
        }
    }
}

pub fn require_match(text: &str, pattern: &str, label: &str) {
    assert!(matches(text, pattern), "{label}: missing /{pattern}/");
}

pub fn require_absent(text: &str, pattern: &str, label: &str) {
    assert!(!matches(text, pattern), "{label}: forbidden /{pattern}/ matched");
}

pub fn require_text(text: &str, needle: &str, label: &str) {
    assert!(text.contains(needle), "{label}: missing {needle:?}");
}

pub fn require_no_text(text: &str, needle: &str, label: &str) {
    assert!(!text.contains(needle), "{label}: found {needle:?}");
}

pub fn line_count(text: &str) -> usize {
    text.split('\n').count()
}

pub fn strip_css_comments(source: &str) -> String {
    match Regex::new(r"(?s)/\*.*?\*/") {
        Ok(re) => re.replace_all(source, "").into_owned(),
        Err(error) => {
            assert!(false, "invalid css comment regex: {error}");
            source.to_string()
        }
    }
}

pub fn ftl_lines(source: &str) -> Vec<(String, String)> {
    let mut entries = Vec::new();
    for raw in source.split('\n') {
        let line = raw.trim_end_matches('\r');
        if line.trim_start().starts_with('#') {
            continue;
        }
        if let Some((left, right)) = line.split_once('=') {
            let key = left.trim();
            if key.is_empty() {
                continue;
            }
            entries.push((key.to_string(), right.trim().to_string()));
        }
    }
    entries
}

pub fn catalog_map(source: &str) -> std::collections::BTreeMap<String, String> {
    let mut map = std::collections::BTreeMap::new();
    for (key, value) in ftl_lines(source) {
        map.insert(key, value);
    }
    map
}

pub fn catalog_value(source: &str, key: &str) -> Option<String> {
    catalog_map(source).remove(key)
}

pub fn placeholders(value: &str) -> Vec<String> {
    let mut found = Vec::new();
    let chars: Vec<char> = value.chars().collect();
    let mut index = 0;
    while index < chars.len() {
        if chars[index] == '{' {
            let mut end = index + 1;
            while end < chars.len() && chars[end] != '}' {
                end += 1;
            }
            if end < chars.len() {
                let inner: String = chars[index + 1..end]
                    .iter()
                    .filter(|c| !matches!(c, '$' | ' ' | '\t' | '\n' | '\r'))
                    .collect();
                found.push(inner);
                index = end + 1;
                continue;
            }
        }
        index += 1;
    }
    found.sort();
    found
}

pub fn placeholders_lower(value: &str) -> Vec<String> {
    placeholders(value)
        .into_iter()
        .filter(|name| {
            !name.is_empty()
                && name
                    .chars()
                    .all(|c| c.is_ascii_lowercase())
        })
        .collect()
}

pub fn parse_ymd(value: &str) -> Option<(i32, i32, i32)> {
    if value.len() < 10 {
        return None;
    }
    let bytes = value.as_bytes();
    if bytes[4] != b'-' || bytes[7] != b'-' {
        return None;
    }
    let year: i32 = match value.get(0..4) {
        Some(part) => match part.parse() {
            Ok(number) => number,
            Err(_) => return None,
        },
        None => return None,
    };
    let month: i32 = match value.get(5..7) {
        Some(part) => match part.parse() {
            Ok(number) => number,
            Err(_) => return None,
        },
        None => return None,
    };
    let day: i32 = match value.get(8..10) {
        Some(part) => match part.parse() {
            Ok(number) => number,
            Err(_) => return None,
        },
        None => return None,
    };
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some((year, month, day))
}

pub fn days_from_civil(year: i32, month: i32, day: i32) -> i32 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = (month + 9) % 12;
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

pub fn civil_from_days(days: i32) -> (i32, i32, i32) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = doy - (153 * mp + 2) / 5 + 1;
    let m = mp + if mp < 10 { 3 } else { -9 };
    let year = y + if m <= 2 { 1 } else { 0 };
    (year, m, d)
}

pub fn ymd_to_days(year: i32, month: i32, day: i32) -> i32 {
    days_from_civil(year, month, day)
}

pub fn date_to_days(value: &str) -> Option<i32> {
    parse_ymd(value).map(|(y, m, d)| days_from_civil(y, m, d))
}

pub fn weekday(days: i32) -> i32 {
    (days + 4).rem_euclid(7)
}

pub fn add_days(days: i32, amount: i32) -> i32 {
    days + amount
}

pub fn iso_day(days: i32) -> String {
    let (year, month, day) = civil_from_days(days);
    format!("{year:04}-{month:02}-{day:02}")
}

pub fn parse_iso_ms(value: &str) -> Option<i64> {
    let (year, month, day) = parse_ymd(value)?;
    let base = days_from_civil(year, month, day) as i64 * 86_400_000;
    if value.len() >= 19 && value.as_bytes().get(10) == Some(&b'T') {
        let hour: i64 = value.get(11..13)?.parse().ok()?;
        let minute: i64 = value.get(14..16)?.parse().ok()?;
        let second: i64 = value.get(17..19)?.parse().ok()?;
        return Some(base + hour * 3_600_000 + minute * 60_000 + second * 1000);
    }
    Some(base)
}

pub fn iso_utc(ms: i64) -> String {
    let days = ms.div_euclid(86_400_000) as i32;
    let millis = ms.rem_euclid(86_400_000);
    let (year, month, day) = civil_from_days(days);
    let hour = millis / 3_600_000;
    let minute = (millis % 3_600_000) / 60_000;
    let second = (millis % 60_000) / 1000;
    let fraction = millis % 1000;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{fraction:03}Z")
}

pub fn utc_ms(year: i32, month: i32, day: i32, hour: i32) -> i64 {
    days_from_civil(year, month, day) as i64 * 86_400_000 + hour as i64 * 3_600_000
}
