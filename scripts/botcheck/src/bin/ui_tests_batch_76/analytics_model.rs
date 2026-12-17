use serde_json::Value;
use std::collections::BTreeSet;

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Slot {
    pub weekday: i64,
    pub hour: i64,
    pub key: String,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Sample {
    pub date: String,
    pub weekday: i64,
    pub hour: i64,
    pub value: f64,
}

#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct Excluded {
    pub incomplete: usize,
    pub missing: usize,
    pub no_denominator: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct InvestigationResult {
    pub state: String,
    pub expected: Option<f64>,
    pub observed_value: Option<f64>,
    pub delta: Option<f64>,
    pub change_percent: Option<f64>,
    pub samples: Vec<Sample>,
    pub min_history: i64,
    pub threshold: Option<f64>,
    pub flagged: Option<bool>,
    pub excluded: Excluded,
    pub observed_rate: Option<f64>,
    pub expected_rate: Option<f64>,
    pub rate_delta: Option<f64>,
    pub observed_index: usize,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SegmentRow {
    pub key: String,
    pub samples: usize,
    pub expected: Option<f64>,
    pub observed: Option<f64>,
    pub contribution: Option<f64>,
    pub expected_numerator: Option<f64>,
    pub observed_numerator: Option<f64>,
    pub numerator_contribution: Option<f64>,
    pub expected_denominator: Option<f64>,
    pub observed_denominator: Option<f64>,
    pub denominator_contribution: Option<f64>,
    pub expected_rate: Option<f64>,
    pub observed_rate: Option<f64>,
    pub rate_change: Option<f64>,
}

#[derive(Clone, Debug, PartialEq)]
pub struct SegmentAnalysis {
    pub rate: bool,
    pub reference: usize,
    pub rows: Vec<SegmentRow>,
    pub observed_total: Option<f64>,
    pub expected_total: Option<f64>,
    pub delta: Option<f64>,
    pub explained: Option<f64>,
    pub residual: Option<f64>,
    pub reconciled: Option<bool>,
    pub observed_rate: Option<f64>,
    pub expected_rate: Option<f64>,
    pub numerator_explained: Option<f64>,
    pub denominator_explained: Option<f64>,
    pub numerator_residual: Option<f64>,
    pub denominator_residual: Option<f64>,
}

fn finite(value: &Value) -> Option<f64> {
    match value {
        Value::Number(number) => number.as_f64(),
        Value::String(text) => match text.trim().parse::<f64>() {
            Ok(parsed) if parsed.is_finite() => Some(parsed),
            _ => None,
        },
        _ => None,
    }
}

fn opt_finite(value: &Value, name: &str) -> Option<f64> {
    match value.get(name) {
        Some(inner) => finite(inner),
        None => None,
    }
}

fn as_bool(value: &Value, name: &str) -> Option<bool> {
    value.get(name).and_then(Value::as_bool)
}

fn as_string(value: &Value, name: &str) -> String {
    match value.get(name).and_then(Value::as_str) {
        Some(text) => text.to_string(),
        None => String::new(),
    }
}

fn median(values: &[Option<f64>]) -> Option<f64> {
    let mut list: Vec<f64> = values.iter().filter_map(|value| *value).collect();
    if list.is_empty() {
        return None;
    }
    list.sort_by(|left, right| {
        if left < right {
            std::cmp::Ordering::Less
        } else if left > right {
            std::cmp::Ordering::Greater
        } else {
            std::cmp::Ordering::Equal
        }
    });
    let middle = list.len() / 2;
    if list.len() % 2 == 1 {
        Some(list[middle])
    } else {
        Some((list[middle - 1] + list[middle]) / 2.0)
    }
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146097 + doe - 719468
}

fn parse_instant(value: &str) -> Option<i64> {
    let bytes = value.as_bytes();
    if bytes.len() < 19 || bytes[4] != b'-' || bytes[7] != b'-'
        || bytes[10] != b'T' && bytes[10] != b' '
        || bytes[13] != b':' || bytes[16] != b':'
    {
        return None;
    }
    let parse_part = |start: usize, end: usize| -> Option<i64> {
        match value[start..end].parse::<i64>() {
            Ok(parsed) => Some(parsed),
            Err(_) => None,
        }
    };
    let year = parse_part(0, 4)?;
    let month = parse_part(5, 7)?;
    let day = parse_part(8, 10)?;
    let hour = parse_part(11, 13)?;
    let minute = parse_part(14, 16)?;
    let second = parse_part(17, 19)?;
    Some(days_from_civil(year, month, day) * 86_400 + hour * 3600 + minute * 60 + second)
}

fn last_sunday_days(year: i64, month: i64) -> i64 {
    let first = days_from_civil(year, month, 1);
    let weekday_first = (first + 4).rem_euclid(7);
    let offset = (6 - weekday_first).rem_euclid(7);
    let next_month = if month == 12 { 1 } else { month + 1 };
    let next_year = if month == 12 { year + 1 } else { year };
    let month_days = days_from_civil(next_year, next_month, 1) - first;
    let mut day = 1 + offset;
    while day + 7 <= month_days {
        day += 7;
    }
    days_from_civil(year, month, day)
}

fn berlin_offset(instant: i64) -> i64 {
    let start = last_sunday_days(2026, 3) * 86_400 + 3600;
    let end = last_sunday_days(2026, 10) * 86_400 + 3600;
    if instant >= start && instant < end {
        7200
    } else {
        3600
    }
}

fn slot_of_instant(instant: i64, zone: &str) -> Slot {
    let offset = if zone == "Europe/Berlin" {
        berlin_offset(instant)
    } else if zone == "UTC" || zone.is_empty() {
        0
    } else {
        0
    };
    let local = instant + offset;
    let local_days = local.div_euclid(86_400);
    let seconds = local.rem_euclid(86_400);
    let hour = seconds / 3600;
    let weekday = (local_days + 4).rem_euclid(7);
    Slot {
        weekday,
        hour,
        key: format!("{weekday}:{hour}"),
    }
}

pub fn slot_of(value: &str, zone: &str) -> Option<Slot> {
    let instant = parse_instant(value)?;
    Some(slot_of_instant(instant, zone))
}

fn is_rate(series: &Value) -> bool {
    let aggregate = as_string(series, "aggregate").to_lowercase();
    if aggregate == "rate" || aggregate == "ratio" || aggregate == "percent" {
        return true;
    }
    let unit = as_string(series, "unit").to_lowercase();
    unit == "%" || unit == "percent" || unit == "percentage"
}

fn scale(series: &Value) -> f64 {
    if let Some(explicit) = opt_finite(series, "rateScale") {
        return explicit;
    }
    let unit = as_string(series, "unit").to_lowercase();
    if unit == "%" || unit == "percent" || unit == "percentage" {
        100.0
    } else {
        1.0
    }
}

fn time_zone(series: &Value) -> String {
    for name in ["reportingTimeZone", "timeZone"] {
        let value = as_string(series, name);
        if !value.is_empty() {
            return value;
        }
    }
    "UTC".to_string()
}

fn interval_seconds(series: &Value) -> i64 {
    let raw = as_string(series, "interval");
    if raw.len() < 2 {
        return 3600;
    }
    let number = match raw[..raw.len() - 1].parse::<i64>() {
        Ok(value) => value,
        Err(_) => return 3600,
    };
    match &raw[raw.len() - 1..] {
        "m" => number * 60,
        "h" => number * 3600,
        "d" => number * 86_400,
        _ => 3600,
    }
}

struct NormalizedBucket {
    bucket: Value,
    start: String,
    date: Option<i64>,
    value: Option<f64>,
    numerator: Option<f64>,
    denominator: Option<f64>,
    complete: bool,
    no_denominator: bool,
    slot: Option<Slot>,
}

fn normalize(series: &Value, zone: &str) -> Vec<NormalizedBucket> {
    let rate = is_rate(series);
    let mut out = Vec::new();
    let buckets = match series.get("buckets").and_then(Value::as_array) {
        Some(list) => list,
        None => return out,
    };
    let series_start = as_string(series, "start");
    let series_instant = parse_instant(&series_start);
    let series_denominator = opt_finite(series, "denominator");
    for (index, bucket) in buckets.iter().enumerate() {
        let start = as_string(bucket, "start");
        let explicit = parse_instant(&start);
        let date = match explicit {
            Some(value) => Some(value),
            None => match series_instant {
                Some(base) => Some(base + index as i64 * interval_seconds(series)),
                None => None,
            },
        };
        let denominator = match opt_finite(bucket, "denominator") {
            Some(value) => Some(value),
            None => series_denominator,
        };
        let complete = as_bool(bucket, "complete") != Some(false)
            && as_bool(bucket, "partial") != Some(true)
            && as_bool(bucket, "incomplete") != Some(true);
        let no_denominator = rate
            && match denominator {
                Some(value) => value <= 0.0,
                None => true,
            };
        let slot = date.map(|value| slot_of_instant(value, zone));
        out.push(NormalizedBucket {
            bucket: bucket.clone(),
            start,
            date,
            value: opt_finite(bucket, "value"),
            numerator: opt_finite(bucket, "numerator"),
            denominator,
            complete,
            no_denominator,
            slot,
        });
    }
    out
}

fn ratio_plain(numerator: Option<f64>, denominator: Option<f64>) -> Option<f64> {
    match (numerator, denominator) {
        (Some(top), Some(bottom)) if bottom > 0.0 => Some(top / bottom),
        _ => None,
    }
}


#[path = "analytics_model_part2.rs"]
mod analytics_model_part2;
pub use analytics_model_part2::*;
