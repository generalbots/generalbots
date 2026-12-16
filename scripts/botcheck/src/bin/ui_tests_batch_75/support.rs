//! Shared helpers for `ui-tests-batch-75`.
//!
//! Every check reads the real repository files with std::fs + regex and
//! collects failures so one `#[test]` reports all broken contracts.

use regex::Regex;
use std::fs;
use std::path::PathBuf;

pub const LOCALES: [&str; 10] = [
    "en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN",
];

pub fn repo_root() -> PathBuf {
    if let Ok(manifest) = std::env::var("CARGO_MANIFEST_DIR") {
        let path = PathBuf::from(manifest);
        if let Some(root) = path.parent().and_then(|p| p.parent()) {
            if root.join("botui").is_dir() || root.join("botserver").is_dir() {
                return root.to_path_buf();
            }
        }
    }
    let mut dir = match std::env::current_dir() {
        Ok(path) => path,
        Err(_) => PathBuf::from("."),
    };
    loop {
        if dir.join("botui").is_dir() && dir.join("botserver").is_dir() {
            return dir;
        }
        if !dir.pop() {
            break;
        }
    }
    PathBuf::from(".")
}

pub fn read(rel: &str) -> String {
    match fs::read_to_string(repo_root().join(rel)) {
        Ok(text) => text,
        Err(_) => String::new(),
    }
}

pub fn suite(rel: &str) -> String {
    read(&format!("botui/ui/suite/{rel}"))
}

pub fn exists(rel: &str) -> bool {
    repo_root().join(rel).exists()
}

pub fn regex_matches(text: &str, pattern: &str) -> bool {
    match Regex::new(pattern) {
        Ok(re) => re.is_match(text),
        Err(_) => false,
    }
}

pub fn count_literal(text: &str, needle: &str) -> usize {
    text.matches(needle).count()
}

pub fn ftl_value(catalog: &str, key: &str) -> Option<String> {
    for line in catalog.lines() {
        let mut parts = line.splitn(2, '=');
        let name = match parts.next() {
            Some(value) => value.trim(),
            None => continue,
        };
        if name != key {
            continue;
        }
        return parts.next().map(|value| value.trim().to_string());
    }
    None
}

pub fn placeholders(value: &str) -> String {
    let mut found = Vec::new();
    let re = Regex::new(r"\{([a-z]+)\}");
    if let Ok(pattern) = re {
        for capture in pattern.captures_iter(value) {
            if let Some(inner) = capture.get(1) {
                found.push(format!("{{{}}}", inner.as_str()));
            }
        }
    }
    found.sort();
    found.join(",")
}

pub fn escape_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn round2(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}

pub fn format_number(value: f64) -> String {
    let rounded = round2(value);
    if (rounded.fract()).abs() < 1e-9 {
        format!("{}", rounded as i64)
    } else {
        format!("{rounded}")
    }
}

pub fn days_from_civil(year: i64, month: u32, day: u32) -> i64 {
    let y = year - if month <= 2 { 1 } else { 0 };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let shifted_month = if month > 2 { month - 3 } else { month + 9 } as i64;
    let doy = (153 * shifted_month + 2) / 5 + day as i64 - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

pub fn civil_from_days(day: i64) -> (i64, u32, u32) {
    let z = day + 719468;
    let era = if z >= 0 { z } else { z - 146096 } / 146097;
    let doe = z - era * 146097;
    let yoe = (doe - doe / 1460 + doe / 36524 - doe / 146096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let d = (doy - (153 * mp + 2) / 5 + 1) as u32;
    let m = if mp < 10 { mp + 3 } else { mp - 9 } as u32;
    (if m <= 2 { y + 1 } else { y }, m, d)
}

pub fn date_from_day(day: i64) -> String {
    let (year, month, date) = civil_from_days(day);
    format!("{year:04}-{month:02}-{date:02}")
}

pub fn parse_day(value: &str) -> Option<i64> {
    let parts: Vec<&str> = value.trim().split('-').collect();
    if parts.len() != 3 {
        return None;
    }
    let year = parts[0].parse::<i64>().ok()?;
    let month = parts[1].parse::<u32>().ok()?;
    let day = parts[2].parse::<u32>().ok()?;
    if !(1..=12).contains(&month) || !(1..=31).contains(&day) {
        return None;
    }
    Some(days_from_civil(year, month, day))
}

pub struct Checks {
    passed: usize,
    failures: Vec<String>,
}

impl Checks {
    pub fn new() -> Self {
        Self {
            passed: 0,
            failures: Vec::new(),
        }
    }

    pub fn check(&mut self, condition: bool, label: impl Into<String>) {
        if condition {
            self.passed += 1;
        } else {
            self.failures.push(label.into());
        }
    }

    pub fn contains(&mut self, text: &str, needle: &str, label: impl Into<String>) {
        let label = label.into();
        self.check(
            text.contains(needle),
            format!("{label}: missing literal {needle:?}"),
        );
    }

    pub fn matches(&mut self, text: &str, pattern: &str, label: impl Into<String>) {
        let label = label.into();
        self.check(
            regex_matches(text, pattern),
            format!("{label}: missing regex {pattern:?}"),
        );
    }

    pub fn absent(&mut self, text: &str, pattern: &str, label: impl Into<String>) {
        let label = label.into();
        self.check(
            !regex_matches(text, pattern),
            format!("{label}: forbidden regex {pattern:?} moved"),
        );
    }

    pub fn finish(self, suite: &str) {
        assert!(
            self.failures.is_empty(),
            "{suite}: {} failed, {} passed\nFAIL {}",
            self.failures.len(),
            self.passed,
            self.failures.join("\nFAIL ")
        );
    }
}
