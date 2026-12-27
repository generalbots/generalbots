use chrono::{NaiveDate, NaiveDateTime};

pub(super) fn parse_ms_date(s: &str) -> Option<NaiveDate> {
    parse_ms_date_time(s).map(|parsed| parsed.date())
}

/// Parses the timestamp forms MS Project writes (`2026-09-01T09:30:00`, with
/// or without an offset) and the plain date form. #3726 — the time part is
/// needed to disclose a 09:30 start instead of silently rounding it away.
pub(super) fn parse_ms_date_time(s: &str) -> Option<NaiveDateTime> {
    let local = strip_offset(s);
    for format in ["%Y-%m-%dT%H:%M:%S", "%Y-%m-%dT%H:%M:%S%.f"] {
        if let Ok(parsed) = NaiveDateTime::parse_from_str(local, format) {
            return Some(parsed);
        }
    }
    NaiveDate::parse_from_str(local, "%Y-%m-%d")
        .ok()
        .and_then(|date| date.and_hms_opt(0, 0, 0))
}

/// The project stores a civil timestamp; a trailing `Z` or `±hh:mm` is cut
/// before parsing and disclosed separately.
fn strip_offset(s: &str) -> &str {
    if let Some(stripped) = s.strip_suffix('Z') {
        return stripped;
    }
    for (index, ch) in s.char_indices() {
        if index >= 19 && (ch == '+' || ch == '-') {
            return &s[..index];
        }
    }
    s
}

/// True when a timestamp carries `Z` or a `±hh:mm` offset. The project stores
/// a civil date, so the importer discloses that the offset is not kept.
pub(super) fn has_timezone_offset(s: &str) -> bool {
    if s.ends_with('Z') {
        return true;
    }
    s.chars()
        .nth(19)
        .map(|ch| ch == '+' || ch == '-')
        .unwrap_or(false)
}

/// Minutes since midnight for an MS Project timestamp.
#[cfg(test)]
pub(super) fn minutes_since_midnight(s: &str) -> Option<u32> {
    let parsed = parse_ms_date_time(s)?;
    let midnight = chrono::NaiveTime::from_hms_opt(0, 0, 0)?;
    Some(
        parsed
            .time()
            .signed_duration_since(midnight)
            .num_minutes() as u32,
    )
}

/// Parses the ISO-8601 duration MS Project puts in `Duration`/`Work`/`Delay`.
/// Supports `P2D`, `PT4H`, `PT4H30M`, `PT8H0M0S` and fractional values, and
/// returns working minutes for a day-based value using `hours_per_day`.
pub(super) fn parse_ms_duration_minutes(raw: Option<&str>, hours_per_day: f32) -> Option<f64> {
    let text = raw?;
    let mut rest = text.strip_prefix('P')?;
    let day_hours = if hours_per_day.is_finite() && hours_per_day > 0.0 {
        f64::from(hours_per_day)
    } else {
        8.0
    };
    if let Some(stripped) = rest.strip_prefix('T') {
        rest = stripped;
    }
    let mut total = 0.0_f64;
    let mut number = String::new();
    let mut saw_unit = false;
    for ch in rest.chars() {
        if ch.is_ascii_digit() || ch == '.' || ch == ',' {
            number.push(if ch == ',' { '.' } else { ch });
            continue;
        }
        let value: f64 = number.parse().ok()?;
        number.clear();
        match ch {
            'W' => total += value * 5.0 * day_hours * 60.0,
            'D' => total += value * day_hours * 60.0,
            'H' => total += value * 60.0,
            'M' => total += value,
            'S' => total += value / 60.0,
            _ => return None,
        }
        saw_unit = true;
    }
    if !number.is_empty() || !saw_unit {
        return None;
    }
    Some(total)
}

pub(super) fn parse_ms_work(work: &Option<String>, hours_per_day: f32) -> Option<f32> {
    let minutes = parse_ms_duration_minutes(work.as_deref(), hours_per_day)?;
    Some((minutes / 60.0) as f32)
}
