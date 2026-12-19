//! Analytics brush rendering, CSV and URL helpers (#3477), reimplemented from
//! `analytics-brush-chart.js`.

use crate::batch_27::batch::brush_model::{
    aggregate, baseline, bucket_value, fmt, format_js_number, is_rate, no_denominator,
    previous_buckets, slice, unit_label, Bucket, Series, CSV_NO_DENOMINATOR,
};
use regex::Regex;
use serde_json::Value;

fn bucket_milliseconds(series: &Series) -> i64 {
    let Some(interval) = series.interval.as_deref() else {
        return 3_600_000;
    };
    let pattern = match Regex::new(r"^(\d+)(m|h|d)$") {
        Ok(regex) => regex,
        Err(_) => return 3_600_000,
    };
    let Some(captures) = pattern.captures(interval) else {
        return 3_600_000;
    };
    let amount = captures
        .get(1)
        .and_then(|m| m.as_str().parse::<i64>().ok())
        .unwrap_or(1);
    let unit = captures.get(2).map(|m| m.as_str()).unwrap_or("h");
    let factor = match unit {
        "m" => 60_000,
        "d" => 86_400_000,
        _ => 3_600_000,
    };
    amount * factor
}

fn days_from_civil(year: i64, month: i64, day: i64) -> i64 {
    let y = if month <= 2 { year - 1 } else { year };
    let era = if y >= 0 { y } else { y - 399 } / 400;
    let yoe = y - era * 400;
    let mp = if month > 2 { month - 3 } else { month + 9 };
    let doy = (153 * mp + 2) / 5 + day - 1;
    let doe = yoe * 365 + yoe / 4 - yoe / 100 + doy;
    era * 146_097 + doe - 719_468
}

fn civil_from_days(days: i64) -> (i64, i64, i64) {
    let z = days + 719_468;
    let era = if z >= 0 { z } else { z - 146_096 } / 146_097;
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let y = yoe + era * 400;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    (
        if month <= 2 { y + 1 } else { y },
        month,
        day,
    )
}

pub fn parse_iso_ms(input: &str) -> Option<i64> {
    let trimmed = input.trim().trim_end_matches('Z');
    let (date, time) = trimmed.split_once('T')?;
    let date_parts: Vec<&str> = date.split('-').collect();
    let time_parts: Vec<&str> = time.split(':').collect();
    if date_parts.len() != 3 || time_parts.len() < 2 {
        return None;
    }
    let year = date_parts[0].parse::<i64>().ok()?;
    let month = date_parts[1].parse::<i64>().ok()?;
    let day = date_parts[2].parse::<i64>().ok()?;
    let hour = time_parts[0].parse::<i64>().ok()?;
    let minute = time_parts[1].parse::<i64>().ok()?;
    let second_text = time_parts.get(2).copied().unwrap_or("0");
    let second = second_text
        .split('.')
        .next()
        .unwrap_or("0")
        .parse::<i64>()
        .ok()?;
    let days = days_from_civil(year, month, day);
    Some((((days * 24 + hour) * 60 + minute) * 60 + second) * 1000)
}

pub fn format_iso_ms(ms: i64) -> String {
    let total_seconds = ms.div_euclid(1000);
    let days = total_seconds.div_euclid(86_400);
    let seconds_of_day = total_seconds.rem_euclid(86_400);
    let (year, month, day) = civil_from_days(days);
    let hour = seconds_of_day / 3600;
    let minute = (seconds_of_day % 3600) / 60;
    let second = seconds_of_day % 60;
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}.000Z")
}

pub fn bucket_time(series: &Series, index: i64) -> Option<i64> {
    let start = parse_iso_ms(series.start.as_deref()?)?;
    Some(start + index * bucket_milliseconds(series))
}

fn encode_uri_component(input: &str) -> String {
    let mut out = String::new();
    for byte in input.bytes() {
        let allowed = byte.is_ascii_alphanumeric()
            || matches!(
                byte,
                b'-' | b'_' | b'.' | b'!' | b'~' | b'*' | b'\'' | b'(' | b')'
            );
        if allowed {
            out.push(byte as char);
        } else {
            out.push_str(&format!("%{byte:02X}"));
        }
    }
    out
}

pub fn records_url(series: &Series, from: i64, to: i64) -> String {
    let Some(start) = bucket_time(series, from) else {
        return String::new();
    };
    let Some(end) = bucket_time(series, to + 1) else {
        return String::new();
    };
    let base = series
        .drilldown
        .clone()
        .unwrap_or_else(|| "/api/ui/analytics/drilldown".to_string());
    let separator = if base.contains('?') { '&' } else { '?' };
    format!(
        "{base}{separator}metric={}&from={}&to={}",
        encode_uri_component(&series.metric),
        encode_uri_component(&format_iso_ms(start)),
        encode_uri_component(&format_iso_ms(end))
    )
}

fn clock_ms(ms: i64) -> String {
    let total_seconds = ms.div_euclid(1000);
    let seconds_of_day = total_seconds.rem_euclid(86_400);
    let hour = seconds_of_day / 3600;
    let minute = (seconds_of_day % 3600) / 60;
    format!("{hour:02}:{minute:02}")
}

#[derive(Default)]
pub struct DescribeOptions {
    pub from: Option<i64>,
    pub to: Option<i64>,
    pub stale: bool,
    pub last_refresh_ms: Option<i64>,
}

pub struct Description {
    pub crumbs: String,
    pub meta: Vec<String>,
    pub status: String,
}

pub fn describe(series: &Series, options: &DescribeOptions) -> Description {
    let count = series.buckets.len() as i64;
    let to = options.to.unwrap_or(count - 1);
    let from = options.from.unwrap_or(0);
    let buckets = slice(series, from, to);
    let before = baseline(series, from, to);
    let previous = previous_buckets(series, from, to);
    let total = aggregate(series, &buckets);
    let full = from == 0 && to == count - 1;
    let refreshed = options.last_refresh_ms.unwrap_or(0);
    let range = format!(
        "{} – {}",
        series.buckets[from as usize].label, series.buckets[to as usize].label
    );
    let label = if full {
        "All intervals".to_string()
    } else {
        range.clone()
    };
    let intervals_text = |value: i64| format!("{value} intervals");
    let baseline_line = if let Some(value) = before {
        format!(
            "Baseline: {} over the previous {}",
            fmt(series, Some(value)),
            intervals_text(to - from + 1)
        )
    } else if !previous.is_empty() && no_denominator(series, &previous) {
        format!(
            "Baseline: no denominator in the previous {}",
            intervals_text(previous.len() as i64)
        )
    } else {
        "Baseline: not enough earlier data".to_string()
    };
    let meta = vec![
        format!("Unit: {}", unit_label(series)),
        baseline_line,
        "Timezone: UTC".to_string(),
        if options.stale {
            format!("Stale — last valid refresh at {}", clock_ms(refreshed))
        } else {
            format!("Refreshed {}", clock_ms(refreshed))
        },
    ];
    let crumbs = if full {
        format!("All {count} intervals")
    } else {
        range
    };
    let status = match total {
        None => format!("{label}: no denominator in this range — no rate can be shown"),
        Some(value) => format!(
            "{label}: {} across {} intervals",
            fmt(series, Some(value)),
            to - from + 1
        ),
    };
    Description { crumbs, meta, status }
}

pub fn render_table_text(series: &Series, buckets: &[Bucket]) -> String {
    let mut out = String::new();
    out.push_str("Records behind the selected intervals");
    out.push_str("Interval");
    out.push_str("Value");
    for bucket in buckets {
        out.push_str(&bucket.label);
        let value = bucket_value(series, bucket);
        out.push_str(&fmt(series, value));
    }
    out.push_str("Total");
    let total = aggregate(series, buckets);
    out.push_str(&fmt(series, total));
    out
}

fn csv_escape(cell: &str) -> String {
    let mut value = cell.to_string();
    if value
        .chars()
        .next()
        .map(|c| matches!(c, '=' | '+' | '-' | '@' | '\t' | '\r'))
        .unwrap_or(false)
    {
        value.insert(0, '\'');
    }
    format!("\"{}\"", value.replace('"', "\"\""))
}

fn csv_value_text(series: &Series, bucket: &Bucket) -> String {
    match bucket_value(series, bucket) {
        Some(value) => format_js_number(value),
        None => {
            if is_rate(series) {
                CSV_NO_DENOMINATOR.to_string()
            } else {
                String::new()
            }
        }
    }
}

pub fn export_csv(series: &Series, from: i64, to: i64) -> String {
    let lo = from.min(to);
    let hi = from.max(to);
    let buckets = slice(series, lo, hi);
    let mut rows: Vec<Vec<String>> = vec![vec![
        "interval".to_string(),
        series.metric.clone(),
        "unit".to_string(),
        series.aggregate.clone(),
    ]];
    for bucket in &buckets {
        rows.push(vec![
            bucket.label.clone(),
            csv_value_text(series, bucket),
            series.unit.clone(),
            series.aggregate.clone(),
        ]);
    }
    let total_text = match aggregate(series, &buckets) {
        Some(value) => format_js_number(value),
        None => {
            if is_rate(series) {
                CSV_NO_DENOMINATOR.to_string()
            } else {
                String::new()
            }
        }
    };
    rows.push(vec![
        "total".to_string(),
        total_text,
        series.unit.clone(),
        series.aggregate.clone(),
    ]);
    rows.iter()
        .map(|row| {
            row.iter()
                .map(|cell| csv_escape(cell))
                .collect::<Vec<_>>()
                .join(",")
        })
        .collect::<Vec<_>>()
        .join("\n")
}

fn json_number(value: Option<&Value>) -> Option<f64> {
    match value {
        Some(Value::Number(number)) => number.as_f64().filter(|v| v.is_finite()),
        Some(Value::String(text)) if !text.is_empty() => {
            text.parse::<f64>().ok().filter(|v| v.is_finite())
        }
        _ => None,
    }
}

pub fn parse_series(json_text: &str) -> Option<Series> {
    let data: Value = serde_json::from_str(json_text).ok()?;
    let object = data.as_object()?;
    let buckets_json = object.get("buckets")?.as_array()?;
    if buckets_json.is_empty() {
        return None;
    }
    let mut buckets = Vec::new();
    for entry in buckets_json {
        let bucket = entry.as_object()?;
        let label = bucket
            .get("label")
            .and_then(Value::as_str)
            .unwrap_or("")
            .to_string();
        let value = json_number(bucket.get("value")).unwrap_or(0.0);
        let numerator = if bucket
            .get("numerator")
            .map(|v| !v.is_null())
            .unwrap_or(false)
        {
            json_number(bucket.get("numerator"))
        } else {
            None
        };
        let denominator = if bucket
            .get("denominator")
            .map(|v| !v.is_null())
            .unwrap_or(false)
        {
            json_number(bucket.get("denominator"))
        } else {
            None
        };
        buckets.push(Bucket {
            label,
            value: Some(value),
            numerator,
            denominator,
        });
    }
    let filters = object
        .get("filters")
        .and_then(Value::as_array)
        .map(|items| {
            items
                .iter()
                .filter_map(|item| item.as_str().map(str::to_string))
                .collect()
        })
        .unwrap_or_default();
    let mut series = Series::new(
        object.get("metric").and_then(Value::as_str).unwrap_or(""),
        object.get("unit").and_then(Value::as_str).unwrap_or(""),
        object.get("aggregate").and_then(Value::as_str).unwrap_or(""),
        object.get("interval").and_then(Value::as_str),
        object.get("start").and_then(Value::as_str),
        buckets,
    );
    series.filters = filters;
    series.denominator = json_number(object.get("denominator"));
    series.rate_scale = json_number(object.get("rateScale"));
    series.drilldown = Some(
        object
            .get("drilldown")
            .and_then(Value::as_str)
            .unwrap_or("/api/ui/analytics/drilldown")
            .to_string(),
    );
    Some(series)
}
