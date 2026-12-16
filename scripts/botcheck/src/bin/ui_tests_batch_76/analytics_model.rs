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

pub fn analyze(series: &Value, observed_index: Option<usize>) -> InvestigationResult {
    let zone = time_zone(series);
    let entries = normalize(series, &zone);
    let threshold = opt_finite(series, "alertThreshold");
    let minimum_raw = match opt_finite(series, "minHistory") {
        Some(value) => value,
        None => match opt_finite(series, "minimumHistory") {
            Some(value) => value,
            None => 3.0,
        },
    };
    let minimum = (minimum_raw.round() as i64).max(1);
    let mut result = InvestigationResult {
        state: "empty".to_string(),
        expected: None,
        observed_value: None,
        delta: None,
        change_percent: None,
        samples: Vec::new(),
        min_history: minimum,
        threshold,
        flagged: None,
        excluded: Excluded::default(),
        observed_rate: None,
        expected_rate: None,
        rate_delta: None,
        observed_index: 0,
    };
    if entries.is_empty() {
        return result;
    }
    let index = match observed_index {
        Some(value) => value.min(entries.len() - 1),
        None => entries.len() - 1,
    };
    result.observed_index = index;
    let observed = &entries[index];
    result.observed_value = observed.value;
    let observed_slot = match &observed.slot {
        Some(slot) => slot.clone(),
        None => return result,
    };
    let mut complete: Vec<&NormalizedBucket> = Vec::new();
    for entry in entries.iter().take(index) {
        let same_slot = match &entry.slot {
            Some(slot) => slot.key == observed_slot.key,
            None => false,
        };
        if !same_slot {
            continue;
        }
        if !entry.complete {
            result.excluded.incomplete += 1;
            continue;
        }
        if entry.value.is_none() {
            result.excluded.missing += 1;
            continue;
        }
        if entry.no_denominator {
            result.excluded.no_denominator += 1;
            continue;
        }
        complete.push(entry);
    }
    result.samples = complete
        .iter()
        .map(|entry| Sample {
            date: entry.start.clone(),
            weekday: match &entry.slot {
                Some(slot) => slot.weekday,
                None => 0,
            },
            hour: match &entry.slot {
                Some(slot) => slot.hour,
                None => 0,
            },
            value: match entry.value {
                Some(value) => value,
                None => 0.0,
            },
        })
        .collect();
    if !observed.complete {
        result.state = "incomplete".to_string();
        return result;
    }
    if observed.value.is_none() {
        result.state = "missing".to_string();
        return result;
    }
    if observed.no_denominator {
        result.state = "no-denominator".to_string();
        return result;
    }
    if complete.is_empty() {
        result.state = "empty".to_string();
        return result;
    }
    if (complete.len() as i64) < minimum {
        result.state = "insufficient".to_string();
        return result;
    }
    let values: Vec<Option<f64>> = complete.iter().map(|entry| entry.value).collect();
    let expected = median(&values);
    let observed_value = match observed.value {
        Some(value) => value,
        None => 0.0,
    };
    result.expected = expected;
    if let Some(expected_value) = expected {
        let delta = observed_value - expected_value;
        result.delta = Some(delta);
        result.change_percent = if expected_value > 0.0 {
            Some(delta / expected_value * 100.0)
        } else {
            None
        };
    }
    if is_rate(series) {
        let expected_numerator = median(
            &complete
                .iter()
                .map(|entry| entry.numerator)
                .collect::<Vec<_>>(),
        );
        let expected_denominator = median(
            &complete
                .iter()
                .map(|entry| entry.denominator)
                .collect::<Vec<_>>(),
        );
        let observed_rate = ratio_plain(observed.numerator, observed.denominator);
        let expected_rate = ratio_plain(expected_numerator, expected_denominator);
        if let (Some(observed_value_rate), Some(expected_value_rate)) =
            (observed_rate, expected_rate)
        {
            let factor = scale(series);
            let observed_scaled = observed_value_rate * factor;
            let expected_scaled = expected_value_rate * factor;
            result.observed_rate = Some(observed_scaled);
            result.expected_rate = Some(expected_scaled);
            result.rate_delta = Some(observed_scaled - expected_scaled);
        }
    }
    result.state = "ok".to_string();
    if let (Some(delta), Some(limit)) = (result.delta, threshold) {
        result.flagged = Some(delta.abs() > limit);
    }
    result
}

fn segment_entry<'a>(bucket: &'a Value, key: &str) -> Option<&'a Value> {
    bucket.get("segments").and_then(|segments| segments.get(key))
}

fn segment_field(bucket: &Value, key: &str, mode: &str) -> Option<f64> {
    if let Some(entry) = segment_entry(bucket, key) {
        if entry.is_object() {
            if as_bool(entry, "complete") == Some(false)
                || as_bool(entry, "partial") == Some(true)
            {
                return None;
            }
            let field = if mode == "value" { "value" } else { mode };
            return opt_finite(entry, field);
        }
        if mode == "value" {
            return finite(entry);
        }
    }
    let map_name = if mode == "numerator" {
        "segmentNumerators"
    } else if mode == "denominator" {
        "segmentDenominators"
    } else {
        ""
    };
    if map_name.is_empty() {
        return None;
    }
    bucket
        .get(map_name)
        .and_then(|map| map.get(key))
        .and_then(finite)
}

fn keys_of(buckets: &[&Value]) -> BTreeSet<String> {
    let mut keys = BTreeSet::new();
    for bucket in buckets {
        if let Some(segments) = bucket.get("segments").and_then(Value::as_object) {
            for key in segments.keys() {
                keys.insert(key.clone());
            }
        }
        for name in ["segmentNumerators", "segmentDenominators"] {
            if let Some(map) = bucket.get(name).and_then(Value::as_object) {
                for key in map.keys() {
                    keys.insert(key.clone());
                }
            }
        }
    }
    keys
}

fn sum_defined(values: &[Option<f64>]) -> Option<f64> {
    let mut total = 0.0;
    let mut seen = false;
    for value in values {
        if let Some(number) = value {
            total += number;
            seen = true;
        }
    }
    if seen {
        Some(total)
    } else {
        None
    }
}

fn difference(observed: Option<f64>, expected: Option<f64>) -> Option<f64> {
    match (observed, expected) {
        (Some(left), Some(right)) => Some(left - right),
        _ => None,
    }
}

fn ratio_scaled(numerator: Option<f64>, denominator: Option<f64>, series: &Value) -> Option<f64> {
    match (numerator, denominator) {
        (Some(top), Some(bottom)) if bottom > 0.0 => Some((top / bottom) * scale(series)),
        _ => None,
    }
}

fn rate_of(bucket: &Value, series: &Value) -> Option<f64> {
    if is_rate(series) {
        return ratio_scaled(
            opt_finite(bucket, "numerator"),
            opt_finite(bucket, "denominator"),
            series,
        );
    }
    match opt_finite(bucket, "value") {
        Some(value) => Some(value),
        None => ratio_scaled(
            opt_finite(bucket, "numerator"),
            opt_finite(bucket, "denominator"),
            series,
        ),
    }
}

fn total_of(observed: &Value, rows: &[SegmentRow], mode: &str) -> Option<f64> {
    let direct = match mode {
        "value" => opt_finite(observed, "value"),
        "numerator" => opt_finite(observed, "numerator"),
        _ => opt_finite(observed, "denominator"),
    };
    if direct.is_some() {
        return direct;
    }
    let values: Vec<Option<f64>> = rows
        .iter()
        .map(|row| match mode {
            "numerator" => row.observed_numerator,
            "denominator" => row.observed_denominator,
            _ => row.observed,
        })
        .collect();
    sum_defined(&values)
}

pub fn analyze_segments(
    series: &Value,
    reference: &[Value],
    observed: Option<&Value>,
) -> SegmentAnalysis {
    let rate = is_rate(series);
    let cohort: Vec<&Value> = reference
        .iter()
        .filter(|bucket| {
            as_bool(bucket, "complete") != Some(false)
                && as_bool(bucket, "partial") != Some(true)
        })
        .collect();
    let mut buckets_for_keys: Vec<&Value> = cohort.clone();
    if let Some(obs) = observed {
        buckets_for_keys.push(obs);
    }
    let keys = keys_of(&buckets_for_keys);
    let mut rows = Vec::new();
    for key in keys {
        let expected = median(
            &cohort
                .iter()
                .map(|bucket| segment_field(bucket, &key, "value"))
                .collect::<Vec<_>>(),
        );
        let observed_value = observed.and_then(|bucket| segment_field(bucket, &key, "value"));
        let expected_numerator = median(
            &cohort
                .iter()
                .map(|bucket| segment_field(bucket, &key, "numerator"))
                .collect::<Vec<_>>(),
        );
        let observed_numerator =
            observed.and_then(|bucket| segment_field(bucket, &key, "numerator"));
        let expected_denominator = median(
            &cohort
                .iter()
                .map(|bucket| segment_field(bucket, &key, "denominator"))
                .collect::<Vec<_>>(),
        );
        let observed_denominator =
            observed.and_then(|bucket| segment_field(bucket, &key, "denominator"));
        let expected_rate = ratio_scaled(expected_numerator, expected_denominator, series);
        let observed_rate = ratio_scaled(observed_numerator, observed_denominator, series);
        let rate_change = difference(observed_rate, expected_rate);
        let contribution = if rate {
            rate_change
        } else {
            difference(observed_value, expected)
        };
        let samples = cohort
            .iter()
            .filter(|bucket| {
                let value = if rate {
                    segment_field(bucket, &key, "numerator")
                } else {
                    segment_field(bucket, &key, "value")
                };
                value.is_some()
            })
            .count();
        rows.push(SegmentRow {
            key,
            samples,
            expected,
            observed: observed_value,
            contribution,
            expected_numerator,
            observed_numerator,
            numerator_contribution: difference(observed_numerator, expected_numerator),
            expected_denominator,
            observed_denominator,
            denominator_contribution: difference(observed_denominator, expected_denominator),
            expected_rate,
            observed_rate,
            rate_change,
        });
    }
    let observed_total = observed.and_then(|obs| total_of(obs, &rows, "value"));
    let expected_total = median(
        &cohort
            .iter()
            .map(|bucket| opt_finite(bucket, "value"))
            .collect::<Vec<_>>(),
    );
    let observed_rate = observed.and_then(|obs| rate_of(obs, series));
    let expected_rate = median(
        &cohort
            .iter()
            .map(|bucket| rate_of(bucket, series))
            .collect::<Vec<_>>(),
    );
    let delta = difference(
        if rate { observed_rate } else { observed_total },
        if rate { expected_rate } else { expected_total },
    );
    let contributions: Vec<Option<f64>> = rows.iter().map(|row| row.contribution).collect();
    let explained = sum_defined(&contributions);
    let residual = match (explained, delta) {
        (Some(explained_value), Some(delta_value)) => Some(delta_value - explained_value),
        _ => None,
    };
    let reconciled = residual.map(|value| value.abs() < 0.000001);
    let observed_numerator = observed.and_then(|obs| total_of(obs, &rows, "numerator"));
    let expected_numerator = median(
        &cohort
            .iter()
            .map(|bucket| opt_finite(bucket, "numerator"))
            .collect::<Vec<_>>(),
    );
    let observed_denominator = observed.and_then(|obs| total_of(obs, &rows, "denominator"));
    let expected_denominator = median(
        &cohort
            .iter()
            .map(|bucket| opt_finite(bucket, "denominator"))
            .collect::<Vec<_>>(),
    );
    let numerator_contributions: Vec<Option<f64>> = rows
        .iter()
        .map(|row| row.numerator_contribution)
        .collect();
    let denominator_contributions: Vec<Option<f64>> = rows
        .iter()
        .map(|row| row.denominator_contribution)
        .collect();
    let numerator_explained = sum_defined(&numerator_contributions);
    let denominator_explained = sum_defined(&denominator_contributions);
    let numerator_delta = difference(observed_numerator, expected_numerator);
    let denominator_delta = difference(observed_denominator, expected_denominator);
    let numerator_residual = match (numerator_explained, numerator_delta) {
        (Some(explained_value), Some(delta_value)) => Some(delta_value - explained_value),
        _ => None,
    };
    let denominator_residual = match (denominator_explained, denominator_delta) {
        (Some(explained_value), Some(delta_value)) => Some(delta_value - explained_value),
        _ => None,
    };
    SegmentAnalysis {
        rate,
        reference: cohort.len(),
        rows,
        observed_total,
        expected_total,
        delta,
        explained,
        residual,
        reconciled,
        observed_rate,
        expected_rate,
        numerator_explained,
        denominator_explained,
        numerator_residual,
        denominator_residual,
    }
}
