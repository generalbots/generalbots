use super::*;
use serde_json::Value;
use std::collections::BTreeSet;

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
