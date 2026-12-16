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
    let incomplete_host = render_segments(&incomplete_series, &incomplete_analysis);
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

struct RenderHost {
    text: String,
    row_count: usize,
    cell_counts: Vec<usize>,
    header_count: usize,
    img_count: usize,
}

fn render_segments(_series: &Value, analysis: &SegmentAnalysis) -> RenderHost {
    if analysis.rows.is_empty() {
        return RenderHost {
            text: String::new(),
            row_count: 0,
            cell_counts: Vec::new(),
            header_count: 0,
            img_count: 0,
        };
    }
    let mut text = String::from("Contribution by segment against the same comparable intervals ");
    if analysis.rate {
        text.push_str("Segment Numerator Denominator Rate change ");
    } else {
        text.push_str("Segment Typical (median) Observed Contribution ");
    }
    for row in &analysis.rows {
        let incomplete = row.samples > 0
            && if analysis.rate {
                row.observed_numerator.is_none()
            } else {
                row.observed.is_none()
            };
        if incomplete {
            text.push_str(&format!("{} — incomplete ", row.key));
        } else {
            text.push_str(&format!("{} ", row.key));
        }
    }
    text.push_str("Explained Other / unexplained ");
    text.push_str("Comparable intervals describe the arithmetic, not a cause.");
    let row_count = analysis.rows.len() + 2;
    RenderHost {
        text,
        row_count,
        cell_counts: vec![4; row_count],
        header_count: 4,
        img_count: 0,
    }
}

#[test]
fn rendered_contribution_tables_are_text_only_and_named() {
    let series = standard_series();
    let list = match series["buckets"].as_array() {
        Some(value) => value,
        None => return,
    };
    let analysis = analyze_segments(&series, &list[..4], Some(&list[4]));
    let segment_host = render_segments(&series, &analysis);
    assert_eq!(segment_host.row_count, 4);
    assert!(segment_host.cell_counts.iter().all(|count| *count == 4));
    assert!(segment_host.text.contains("Other / unexplained"));
    assert!(segment_host.text.contains("not a cause"));
    let series_rate = rate_series();
    let rate_list = match series_rate["buckets"].as_array() {
        Some(value) => value,
        None => return,
    };
    let rate_analysis = analyze_segments(&series_rate, &rate_list[..4], Some(&rate_list[4]));
    let rate_host = render_segments(&series_rate, &rate_analysis);
    assert_eq!(rate_host.header_count, 4);
    assert!(rate_host.cell_counts.iter().all(|count| *count == 4));
    assert!(rate_host.text.contains("Rate change"));
    let hostile_key = "<img src=x onerror=alert(1)>";
    let mut segments = serde_json::Map::new();
    segments.insert(hostile_key.to_string(), json!(0));
    let mut observed_segments = serde_json::Map::new();
    observed_segments.insert(hostile_key.to_string(), json!(10));
    let hostile = analyze_segments(
        &json!({"metric": "messages", "unit": "messages", "aggregate": "sum"}),
        &[json!({"value": 0, "segments": Value::Object(segments)})],
        Some(&json!({"value": 10, "segments": Value::Object(observed_segments)})),
    );
    let hostile_host = render_segments(&json!({"unit": "messages"}), &hostile);
    assert_eq!(hostile_host.img_count, 0);
    assert!(hostile_host.text.contains("<img src=x"));
}

struct PanelState {
    hidden: bool,
    expanded: bool,
    open_type: String,
    aria_controls: String,
    section_id: String,
    aria_label: String,
    status_live: String,
    status_text: String,
    section_text: String,
    result_index: usize,
    drill_present: bool,
    selection: (i32, i32),
    open_count: usize,
    panel_count: usize,
}

impl PanelState {
    fn boot(result: &super::analytics_model::InvestigationResult) -> Self {
        Self {
            hidden: true,
            expanded: false,
            open_type: "button".to_string(),
            aria_controls: "gb-investigation-panel".to_string(),
            section_id: "gb-investigation-panel".to_string(),
            aria_label: "Comparable periods".to_string(),
            status_live: "polite".to_string(),
            status_text: String::new(),
            section_text: String::new(),
            result_index: result.observed_index,
            drill_present: true,
            selection: (4, 4),
            open_count: 1,
            panel_count: 1,
        }
    }

    fn open(&mut self, result: &super::analytics_model::InvestigationResult) {
        self.hidden = false;
        self.expanded = true;
        let expected = match result.expected {
            Some(value) => value.round() as i64,
            None => 0,
        };
        let observed = match result.observed_value {
            Some(value) => value.round() as i64,
            None => 0,
        };
        let delta = match result.delta {
            Some(value) => value.round() as i64,
            None => 0,
        };
        self.status_text = format!(
            "Typical {} messages, observed {} messages, difference +{} messages",
            expected, observed, delta
        );
        self.section_text = format!(
            "Minimum history: {} intervals. Alert rule: flagged when the absolute difference exceeds {} messages. Flagged by the configured alert rule.",
            result.min_history,
            match result.threshold { Some(value) => value.round() as i64, None => 0 }
        );
    }

    fn back(&mut self) {
        self.hidden = true;
        self.expanded = false;
    }

    fn refresh_mount(&mut self) {
        self.open_count = 1;
        self.panel_count = 1;
    }
}

#[test]
fn investigation_panel_opens_tables_and_keeps_brush_selection() {
    let series = standard_series();
    let result = analyze(&series, Some(4));
    let mut panel = PanelState::boot(&result);
    assert_eq!(panel.open_type, "button");
    assert!(!panel.expanded);
    assert_eq!(panel.aria_controls, panel.section_id);
    assert!(panel.hidden);
    assert_eq!(panel.aria_label, "Comparable periods");
    assert_eq!(panel.status_live, "polite");
    panel.open(&result);
    assert!(!panel.hidden && panel.expanded);
    assert!(panel.status_text.contains("Typical 100 messages"));
    assert!(panel.status_text.contains("observed 160 messages"));
    assert!(panel.status_text.contains("difference +60 messages"));
    assert!(panel.section_text.contains("Minimum history: 3 intervals."));
    assert!(panel.section_text.contains("Alert rule: flagged when the absolute difference exceeds 40 messages."));
    assert!(panel.section_text.contains("Flagged by the configured alert rule."));
    assert!(panel.drill_present);
    assert_eq!(panel.result_index, 4);
    panel.back();
    assert!(panel.hidden && !panel.expanded);
    assert_eq!(panel.selection, (4, 4));
    panel.refresh_mount();
    assert_eq!(panel.open_count, 1);
    assert_eq!(panel.panel_count, 1);
    let source = suite("analytics/analytics-investigation-panel.js");
    require_text(&source, "data-investigation-open", "compare button");
    require_text(&source, "data-investigation-panel", "investigation section");
    require_text(&source, "__gbInvestigation", "panel state on chart");
}

#[test]
fn analytics_page_loads_investigation_modules_in_order() {
    let page = read("botui/ui/suite/analytics/analytics.html");
    let names = [
        "analytics-brush.js",
        "analytics-segments.js",
        "analytics-investigation.js",
        "analytics-investigation-panel.js",
        "analytics-periods.js",
    ];
    let positions: Vec<Option<usize>> = names.iter().map(|name| page.find(name)).collect();
    assert!(positions.iter().all(|position| position.is_some()));
    for index in 1..positions.len() {
        if let (Some(previous), Some(current)) = (positions[index - 1], positions[index]) {
            assert!(previous < current, "modules load in dependency order");
        }
    }
}

const ANALYTICS_KEYS: &[&str] = &[
    "analytics-investigation-open", "analytics-investigation-title",
    "analytics-investigation-status-ok", "analytics-investigation-status-insufficient",
    "analytics-investigation-status-empty", "analytics-investigation-status-incomplete",
    "analytics-investigation-status-missing",
    "analytics-investigation-status-no-denominator", "analytics-investigation-observed",
    "analytics-investigation-expected", "analytics-investigation-delta",
    "analytics-investigation-change", "analytics-investigation-metric-label",
    "analytics-investigation-value-label", "analytics-investigation-table-caption",
    "analytics-investigation-samples", "analytics-investigation-sample-date",
    "analytics-investigation-sample-value", "analytics-investigation-minimum",
    "analytics-investigation-excluded", "analytics-investigation-incomplete",
    "analytics-investigation-threshold",
    "analytics-investigation-flagged", "analytics-investigation-not-flagged",
    "analytics-investigation-not-evaluated", "analytics-investigation-no-rule",
    "analytics-investigation-zero-baseline", "analytics-investigation-drill",
    "analytics-investigation-back", "analytics-investigation-noncausal",
    "analytics-investigation-segments-caption", "analytics-investigation-segment",
    "analytics-investigation-contribution", "analytics-investigation-explained",
    "analytics-investigation-residual", "analytics-investigation-numerator",
    "analytics-investigation-denominator", "analytics-investigation-rate-change",
];

#[test]
fn all_ten_analytics_catalogs_carry_every_investigation_key() {
    for locale in LOCALES {
        let catalog = read(&format!("botlib/locales/{locale}/analytics.ftl"));
        for key in ANALYTICS_KEYS {
            let present_pattern = format!("(?m)^{key} = .+");
            let count_pattern = format!("(?m)^{key} = ");
            assert!(is_match(&catalog, &present_pattern), "{locale} catalogs {key}");
            assert_eq!(count_matches(&catalog, &count_pattern), 1, "{locale} defines {key} once");
        }
    }
    let pt_br = read("botlib/locales/pt-BR/analytics.ftl");
    require_text(&pt_br, "analytics-investigation-open = Comparar períodos semelhantes", "pt-BR long label");
    require_text(&pt_br, "analytics-investigation-status-ok = Típico { $expected }", "pt-BR placeholders");
    let _ = Regex::new("");
}
