use super::analytics_model::{
    analyze, analyze_segments, slot_of, SegmentAnalysis, SegmentRow,
};
use super::support::{count_matches, is_match, read, require_text, suite, LOCALES};
use regex::Regex;
use serde_json::{json, Value};

fn starts() -> Vec<&'static str> {
    vec![
        "2026-01-05T08:00:00Z",
        "2026-01-12T08:00:00Z",
        "2026-02-02T08:00:00Z",
        "2026-03-30T07:00:00Z",
        "2026-04-06T07:00:00Z",
    ]
}

fn segment_weeks() -> Vec<Value> {
    vec![
        json!({"channel": 40, "other": 55}),
        json!({"channel": 45, "other": 55}),
        json!({"channel": 45, "other": 55}),
        json!({"channel": 50, "other": 55}),
        json!({"channel": 95, "other": 65}),
    ]
}

fn nums(values: &[f64]) -> Vec<Value> {
    values.iter().map(|value| json!(value)).collect()
}

fn make_series(values: &[Value], segment_sets: &[Value]) -> Value {
    let start_list = starts();
    let buckets: Vec<Value> = start_list
        .iter()
        .enumerate()
        .map(|(index, start)| {
            json!({
                "label": "Mon 09",
                "start": start,
                "value": values[index],
                "segments": segment_sets[index]
            })
        })
        .collect();
    json!({
        "metric": "messages",
        "unit": "messages",
        "aggregate": "sum",
        "interval": "1h",
        "start": start_list[0],
        "timeZone": "Europe/Berlin",
        "minHistory": 3,
        "alertThreshold": 40,
        "buckets": buckets
    })
}

fn standard_series() -> Value {
    make_series(&nums(&[95.0, 100.0, 100.0, 105.0, 160.0]), &segment_weeks())
}

fn find_row<'a>(analysis: &'a SegmentAnalysis, key: &str) -> Option<&'a SegmentRow> {
    analysis.rows.iter().find(|row| row.key == key)
}

#[test]
fn comparable_cohort_uses_same_local_slot_and_median() {
    let series = standard_series();
    let result = analyze(&series, Some(4));
    assert_eq!(result.state, "ok");
    assert_eq!(result.expected, Some(100.0));
    assert_eq!(result.observed_value, Some(160.0));
    assert_eq!(result.delta, Some(60.0));
    assert_eq!(result.change_percent, Some(60.0));
    assert_eq!(result.samples.len(), 4);
    let values: Vec<f64> = result.samples.iter().map(|sample| sample.value).collect();
    assert_eq!(values, vec![95.0, 100.0, 100.0, 105.0]);
    assert!(result.samples.iter().all(|sample| sample.hour == 9));
    assert!(result.samples.iter().all(|sample| sample.weekday == 1));
    assert!(result.samples.iter().all(|sample| sample.date.starts_with("2026-")));
    assert_eq!(result.min_history, 3);
    assert_eq!(result.threshold, Some(40.0));
    assert_eq!(result.flagged, Some(true));
    assert_eq!(result.excluded.incomplete, 0);
    assert_eq!(result.excluded.missing, 0);
    assert_eq!(result.excluded.no_denominator, 0);

    let calm_series = make_series(&nums(&[95.0, 100.0, 100.0, 105.0, 120.0]), &segment_weeks());
    let calm = analyze(&calm_series, Some(4));
    assert_eq!(calm.state, "ok");
    assert_eq!(calm.delta, Some(20.0));
    assert_eq!(calm.flagged, Some(false));
    assert_eq!(calm.samples.len(), 4);
}

#[test]
fn dst_slots_handle_fall_back_and_spring_gap() {
    let fall_back_a = slot_of("2026-10-25T00:30:00Z", "Europe/Berlin");
    let fall_back_b = slot_of("2026-10-25T01:30:00Z", "Europe/Berlin");
    assert!(fall_back_a.is_some() && fall_back_a == fall_back_b);
    if let Some(slot) = fall_back_a {
        assert_eq!(slot.key, "0:2");
    }
    let spring = slot_of("2026-03-29T01:00:00Z", "Europe/Berlin");
    assert_eq!(spring.map(|slot| slot.hour), Some(3));
}

#[test]
fn incomplete_missing_and_denominatorless_buckets_never_enter_the_cohort() {
    let dirty_starts = [
        "2026-01-05T08:00:00Z",
        "2026-01-12T08:00:00Z",
        "2026-02-09T08:00:00Z",
        "2026-02-16T08:00:00Z",
        "2026-03-16T08:00:00Z",
        "2026-04-06T07:00:00Z",
    ];
    let dirty_values = [json!(95), json!(100), json!(1000), Value::Null, json!(105), json!(160)];
    let buckets: Vec<Value> = dirty_starts
        .iter()
        .enumerate()
        .map(|(index, start)| {
            json!({
                "label": "Mon 09",
                "start": start,
                "value": dirty_values[index],
                "complete": index != 2
            })
        })
        .collect();
    let dirty = json!({
        "metric": "messages",
        "unit": "messages",
        "aggregate": "sum",
        "interval": "1h",
        "start": dirty_starts[0],
        "timeZone": "Europe/Berlin",
        "minHistory": 3,
        "alertThreshold": 40,
        "buckets": buckets
    });
    let dirty_result = analyze(&dirty, Some(5));
    assert_eq!(dirty_result.state, "ok");
    assert_eq!(dirty_result.expected, Some(100.0));
    assert_eq!(dirty_result.samples.len(), 3);
    assert_eq!(dirty_result.excluded.incomplete, 1);
    assert_eq!(dirty_result.excluded.missing, 1);
    assert_eq!(dirty_result.excluded.no_denominator, 0);

    let short_starts = [
        "2026-01-05T08:00:00Z",
        "2026-01-12T08:00:00Z",
        "2026-04-06T07:00:00Z",
    ];
    let short_values = [json!(95), json!(100), json!(160)];
    let short_buckets: Vec<Value> = short_starts
        .iter()
        .enumerate()
        .map(|(index, start)| {
            json!({"label": "Mon 09", "start": start, "value": short_values[index]})
        })
        .collect();
    let short = json!({
        "metric": "messages",
        "unit": "messages",
        "aggregate": "sum",
        "interval": "1h",
        "start": short_starts[0],
        "timeZone": "Europe/Berlin",
        "minHistory": 3,
        "buckets": short_buckets
    });
    let short_result = analyze(&short, Some(2));
    assert_eq!(short_result.state, "insufficient");
    assert_eq!(short_result.expected, None);
    assert_eq!(short_result.samples.len(), 2);
    assert_eq!(short_result.min_history, 3);
}

#[test]
fn zero_baseline_missing_partial_and_no_rule_are_honest() {
    let empty_segments = vec![json!({}), json!({}), json!({}), json!({}), json!({})];
    let zero = make_series(&nums(&[0.0, 0.0, 0.0, 0.0, 5.0]), &empty_segments);
    let zero_result = analyze(&zero, Some(4));
    assert_eq!(zero_result.state, "ok");
    assert_eq!(zero_result.expected, Some(0.0));
    assert_eq!(zero_result.delta, Some(5.0));
    assert_eq!(zero_result.change_percent, None);

    let missing = make_series(
        &vec![json!(95), json!(100), json!(100), json!(105), Value::Null],
        &segment_weeks(),
    );
    assert_eq!(analyze(&missing, Some(4)).state, "missing");

    let mut partial = standard_series();
    partial["buckets"][4]["complete"] = json!(false);
    let partial_result = analyze(&partial, Some(4));
    assert_eq!(partial_result.state, "incomplete");
    assert_eq!(partial_result.expected, None);

    let mut no_rule = standard_series();
    if let Some(object) = no_rule.as_object_mut() {
        object.remove("alertThreshold");
    }
    let no_rule_result = analyze(&no_rule, Some(4));
    assert_eq!(no_rule_result.threshold, None);
    assert_eq!(no_rule_result.flagged, None);
}

#[test]
fn additive_segments_reconcile_and_expose_residual() {
    let series = standard_series();
    let buckets = series["buckets"].as_array();
    let list = match buckets {
        Some(value) => value,
        None => {
            assert!(false, "buckets missing");
            return;
        }
    };
    let reference = &list[..4];
    let analysis = analyze_segments(&series, reference, Some(&list[4]));
    let channel = match find_row(&analysis, "channel") {
        Some(row) => row,
        None => {
            assert!(false, "channel row missing");
            return;
        }
    };
    let other = match find_row(&analysis, "other") {
        Some(row) => row,
        None => {
            assert!(false, "other row missing");
            return;
        }
    };
    assert_eq!(channel.expected, Some(45.0));
    assert_eq!(channel.observed, Some(95.0));
    assert_eq!(channel.contribution, Some(50.0));
    assert_eq!(other.expected, Some(55.0));
    assert_eq!(other.contribution, Some(10.0));
    assert_eq!(analysis.delta, Some(60.0));
    assert_eq!(analysis.explained, Some(60.0));
    assert_eq!(analysis.residual, Some(0.0));
    assert_eq!(analysis.reconciled, Some(true));

    let mut incomplete_segments = segment_weeks();
    incomplete_segments[4] = json!({"channel": {"value": 95, "complete": false}, "other": 65});
    let incomplete_series = make_series(&nums(&[95.0, 100.0, 100.0, 105.0, 160.0]), &incomplete_segments);
    let inc_buckets = incomplete_series["buckets"].as_array();
    let inc_list = match inc_buckets {
        Some(value) => value,
        None => return,
    };
    let incomplete_analysis = analyze_segments(
        &incomplete_series,
        &inc_list[..4],
        Some(&inc_list[4]),
    );
    let incomplete_row = match find_row(&incomplete_analysis, "channel") {
        Some(row) => row,
        None => return,
    };
    assert_eq!(incomplete_row.expected, Some(45.0));
    assert_eq!(incomplete_row.observed, None);
    assert_eq!(incomplete_row.contribution, None);
    assert_eq!(incomplete_analysis.explained, Some(10.0));
    assert_eq!(incomplete_analysis.residual, Some(50.0));
    let incomplete_host =
        rendered_contribution_tables_are_text_only_and_named::render_segments(&incomplete_series, &incomplete_analysis);
    assert!(incomplete_host.text.contains("channel — incomplete"));

    let residual_series = make_series(
        &nums(&[100.0, 100.0, 100.0, 100.0, 160.0]),
        &[
            json!({"channel": 40, "other": 59}),
            json!({"channel": 40, "other": 59}),
            json!({"channel": 40, "other": 59}),
            json!({"channel": 40, "other": 59}),
            json!({"channel": 45, "other": 55}),
        ],
    );
    let res_list = match residual_series["buckets"].as_array() {
        Some(value) => value,
        None => return,
    };
    let residual = analyze_segments(&residual_series, &res_list[..4], Some(&res_list[4]));
    assert_eq!(residual.explained, Some(1.0));
    assert_eq!(residual.residual, Some(59.0));
    assert_eq!(residual.reconciled, Some(false));
}

fn rate_series() -> Value {
    let start_list = starts();
    let mut buckets = Vec::new();
    for start in &start_list[..4] {
        buckets.push(json!({
            "label": "Mon 09", "start": start, "value": 5,
            "numerator": 50, "denominator": 1000,
            "segments": {
                "channel": {"numerator": 30, "denominator": 400},
                "other": {"numerator": 20, "denominator": 600}
            }
        }));
    }
    buckets.push(json!({
        "label": "Mon 09", "start": start_list[4], "value": 8,
        "numerator": 80, "denominator": 1000,
        "segments": {
            "channel": {"numerator": 60, "denominator": 600},
            "other": {"numerator": 20, "denominator": 400}
        }
    }));
    json!({
        "metric": "error_rate", "unit": "%", "aggregate": "rate", "interval": "1h",
        "start": start_list[0], "timeZone": "Europe/Berlin", "rateScale": 100,
        "buckets": buckets
    })
}

#[test]
fn rates_reconcile_numerator_and_denominator_separately() {
    let series = rate_series();
    let result = analyze(&series, Some(4));
    assert_eq!(result.state, "ok");
    assert_eq!(result.observed_rate, Some(8.0));
    assert_eq!(result.expected_rate, Some(5.0));
    assert_eq!(result.rate_delta, Some(3.0));
    let list = match series["buckets"].as_array() {
        Some(value) => value,
        None => return,
    };
    let analysis = analyze_segments(&series, &list[..4], Some(&list[4]));
    let channel = match find_row(&analysis, "channel") {
        Some(row) => row,
        None => return,
    };
    let other = match find_row(&analysis, "other") {
        Some(row) => row,
        None => return,
    };
    assert_eq!(channel.numerator_contribution, Some(30.0));
    assert_eq!(channel.denominator_contribution, Some(200.0));
    assert_eq!(channel.rate_change, Some(2.5));
    assert_eq!(other.numerator_contribution, Some(0.0));
    assert_eq!(other.denominator_contribution, Some(-200.0));
    assert_eq!(analysis.numerator_explained, Some(30.0));
    assert_eq!(analysis.denominator_explained, Some(0.0));
    let residual = match analysis.residual {
        Some(value) => value,
        None => 0.0,
    };
    assert!((residual - (-1.1666666667)).abs() < 0.000001);
}

#[test]
fn zero_denominator_is_no_rate_never_nan_or_infinity() {
    let start_list = starts();
    let mut buckets = Vec::new();
    for start in &start_list[..4] {
        buckets.push(json!({
            "label": "Mon 09", "start": start, "value": 0,
            "numerator": 0, "denominator": 0,
            "segments": {"channel": {"numerator": 0, "denominator": 0}}
        }));
    }
    buckets.push(json!({
        "label": "Mon 09", "start": start_list[4], "value": 0,
        "numerator": 10, "denominator": 0,
        "segments": {"channel": {"numerator": 10, "denominator": 0}}
    }));
    let series = json!({
        "metric": "error_rate", "unit": "%", "aggregate": "rate", "interval": "1h",
        "start": start_list[0], "timeZone": "Europe/Berlin", "buckets": buckets
    });
    assert_eq!(analyze(&series, Some(4)).state, "no-denominator");
    let list = match series["buckets"].as_array() {
        Some(value) => value,
        None => return,
    };
    let analysis = analyze_segments(&series, &list[..4], Some(&list[4]));
    assert!(analysis.rate);
    assert_eq!(analysis.observed_rate, None);
    assert_eq!(analysis.expected_rate, None);
    assert_eq!(analysis.rows[0].rate_change, None);
    assert_eq!(analysis.delta, None);
    for value in [
        analysis.observed_rate,
        analysis.expected_rate,
        analysis.rows[0].rate_change,
    ] {
        assert!(value.is_none() || matches!(value, Some(item) if item.is_finite()));
    }
}

#[path = "rendered_contribution_tables_are_text_only_and_named.rs"]
mod rendered_contribution_tables_are_text_only_and_named;
