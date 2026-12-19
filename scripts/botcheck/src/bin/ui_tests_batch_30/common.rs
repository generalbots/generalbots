use regex::Regex;
use std::path::PathBuf;

pub const LOCALES: [&str; 10] = ["en", "it", "ru", "pt-BR", "es", "fr", "de", "ja", "ko", "zh-CN"];

pub fn repo_root() -> Result<PathBuf, String> {
    if let Ok(manifest_dir) = std::env::var("CARGO_MANIFEST_DIR") {
        let dir = PathBuf::from(manifest_dir);
        if let Some(root) = dir.parent().and_then(|scripts| scripts.parent()) {
            if root.join("botui/ui/suite").is_dir() && root.join("botserver").is_dir() {
                return Ok(root.to_path_buf());
            }
        }
    }
    let mut current = std::env::current_dir().map_err(|error| format!("cwd: {error}"))?;
    loop {
        if current.join("botui/ui/suite").is_dir() && current.join("botserver").is_dir() {
            return Ok(current);
        }
        if !current.pop() {
            return Err("repository root not found".to_string());
        }
    }
}

pub fn read_repo(relative: &str) -> Result<String, String> {
    let path = repo_root()?.join(relative);
    std::fs::read_to_string(&path).map_err(|error| format!("read {}: {error}", path.display()))
}

pub fn esc_html(value: &str) -> String {
    value
        .replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

pub fn attr(tag: &str, name: &str) -> Option<String> {
    let pattern = format!(r#"\b{}="([^"]*)""#, regex::escape(name));
    let re = Regex::new(&pattern).ok()?;
    re.captures(tag)
        .and_then(|caps| caps.get(1))
        .map(|value| value.as_str().to_string())
}

pub fn find_pos(text: &str, needle: &str) -> Result<usize, String> {
    text.find(needle)
        .ok_or_else(|| format!("missing {needle:?}"))
}

pub fn between<'a>(text: &'a str, start: &str, end: &str) -> Result<&'a str, String> {
    let start_at = find_pos(text, start)?;
    let after_start = &text[start_at + start.len()..];
    let end_at = find_pos(after_start, end)?;
    Ok(&after_start[..end_at])
}

pub fn assert_locale_keys(catalog_template: &str, keys: &[&str]) -> Result<(), String> {
    for locale in LOCALES {
        let path = catalog_template.replace("{locale}", locale);
        let catalog = read_repo(&path)?;
        for key in keys {
            assert!(
                catalog.contains(&format!("{key} =")),
                "{locale} carries {key}"
            );
        }
    }
    Ok(())
}

pub fn format_iso_ms(ms: i64) -> String {
    let seconds = ms.div_euclid(1000);
    let millis = ms.rem_euclid(1000);
    let days = seconds.div_euclid(86_400);
    let day_seconds = seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = day_seconds / 3600;
    let minute = (day_seconds % 3600) / 60;
    let second = day_seconds % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.{millis:03}Z")
}

pub fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let year = if month <= 2 { year - 1 } else { year };
    let era = (if year >= 0 { year } else { year - 399 }) / 400;
    let year_of_era = year - era * 400;
    let month_prime = if month > 2 { month - 3 } else { month + 9 };
    let day_of_year = (153 * month_prime + 2) / 5 + day - 1;
    let day_of_era = year_of_era * 365 + year_of_era / 4 - year_of_era / 100 + day_of_year;
    era * 146_097 + day_of_era - 719_468
}

pub fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = (if z >= 0 { z } else { z - 146_096 }) / 146_097;
    let day_of_era = z - era * 146_097;
    let year_of_era =
        (day_of_era - day_of_era / 1_460 + day_of_era / 36_524 - day_of_era / 146_096) / 365;
    let year = year_of_era + era * 400;
    let day_of_year =
        day_of_era - (365 * year_of_era + year_of_era / 4 - year_of_era / 100);
    let month_prime = (5 * day_of_year + 2) / 153;
    let day = day_of_year - (153 * month_prime + 2) / 5 + 1;
    let month = month_prime + if month_prime < 10 { 3 } else { -9 };
    let year = year + if month <= 2 { 1 } else { 0 };
    (year, month, day)
}
