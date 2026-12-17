//! Port of `botui/ui/suite/tests/webtest-slides-analytics/10_analytics.js`
//! (analytics state/compute/prune assertions).

use super::analytics_compute_model::{compute, csv_summary, csv_viewers, prune};
use super::analytics_state_model::{
    bucket_device, bucket_geo, date_label, fresh_state, num_f64, num_str, num_value, pseudonym,
    BASE_TS, SLIDE_COUNT,
};
use super::slides_analytics_test_support::{
    event, field_num, field_text, fixed_stream, json_string, rows_of, seeded, with_events,
};
use super::support::{forbid_text, require_text, suite};
use serde_json::{json, Value};

#[test]
fn analytics_layers_are_dom_free_and_window_guarded() {
    for rel in [
        "slides/modules/66_analytics_state.js",
        "slides/modules/67_analytics_compute.js",
        "slides/modules/68_analytics_qa.js",
        "slides/modules/69_analytics_polls.js",
    ] {
        let src = suite(rel);
        require_text(&src, "typeof window !== \"undefined\"", &format!("{rel} global guard"));
        forbid_text(&src, "document.", &format!("{rel} DOM-free"));
    }
}

#[test]
fn four_shipped_namespaces_merge_into_one_analytics_object() {
    let state_src = suite("slides/modules/66_analytics_state.js");
    for needle in [
        "A.fresh = fresh;",
        "A.load = function (explicit) {",
        "A.save = function (state, explicit) {",
        "A.tr = function (key, fallback, params) {",
        "A.num = function (value, fallback) {",
        "A.pseudonym = function (id) {",
        "A.bucketDevice = function (raw) {",
        "A.bucketGeo = function (raw) {",
    ] {
        require_text(&state_src, needle, "state namespace export");
    }
    require_text(&state_src, "A.seed = function (state, count) {", "seed exported");
    let compute_src = suite("slides/modules/67_analytics_compute.js");
    require_text(&compute_src, "A.compute = function (state) {", "compute exported");
    require_text(&compute_src, "A.csv = {};", "csv exported");
    require_text(&compute_src, "A.prune = function (state, now) {", "prune exported");
    let qa_src = suite("slides/modules/68_analytics_qa.js");
    require_text(&qa_src, "var QA = A.qa = A.qa || {};", "qa namespace");
    require_text(&qa_src, "QA.upvote = function (state, id, viewerId) {", "qa.upvote exported");
    let polls_src = suite("slides/modules/69_analytics_polls.js");
    require_text(&polls_src, "var P = A.polls = A.polls || {};", "polls namespace");
    require_text(&polls_src, "P.results = function (state, id) {", "polls.results exported");
}

#[test]
fn fresh_has_stable_empty_deck_scoped_shape() {
    let state = fresh_state();
    assert_eq!(field_num(&state, "version"), 1.0, "unexpected state version");
    assert_eq!(field_num(&state, "slideCount"), SLIDE_COUNT as f64, "slideCount mismatch");
    let options = state.get("options").cloned();
    let opts = match options {
        Some(value) => value,
        None => json!({}),
    };
    assert_eq!(opts.get("anonymise").and_then(Value::as_bool), Some(true), "anonymise default");
    assert_eq!(field_num(&opts, "retentionDays"), 90.0, "retention default");
    for key in ["viewers", "events", "questions", "polls"] {
        assert!(rows_of(&state, key).is_empty(), "{key} not empty");
    }
    let follow = match state.get("follow").cloned() {
        Some(value) => value,
        None => json!({}),
    };
    assert_eq!(field_num(&follow, "presenterSlide"), 0.0, "follow presenter slide");
    assert!(matches!(follow.get("devices"), Some(Value::Array(_))), "follow devices array");
    let console = match state.get("console").cloned() {
        Some(value) => value,
        None => json!({}),
    };
    assert_eq!(field_num(&console, "startedAt"), BASE_TS, "console anchor");
    assert_eq!(json_string(&fresh_state()), json_string(&state), "fresh() deterministic");
}

#[test]
fn fresh_carries_no_personal_fields() {
    let state = fresh_state();
    let keys: Vec<String> = match state.as_object() {
        Some(obj) => obj.keys().cloned().collect(),
        None => Vec::new(),
    };
    for forbidden in ["email", "name", "viewerId"] {
        assert!(!keys.iter().any(|key| key == forbidden), "{forbidden} leaked into fresh state");
    }
}

#[test]
fn num_coerces_valid_numbers_and_falls_back_for_malformed() {
    assert_eq!(num_str("12", 0.0), 12.0, "numeric string coerced");
    assert_eq!(num_str("x", 7.0), 7.0, "non-numeric string defaulted");
    assert_eq!(num_f64(f64::NAN, 7.0), 7.0, "NaN defaulted");
    assert_eq!(num_f64(f64::INFINITY, 7.0), 7.0, "Infinity defaulted");
}

#[test]
fn pseudonym_is_deterministic_and_opaque() {
    let first = pseudonym("viewer-1");
    assert_eq!(first, pseudonym("viewer-1"), "pseudonym reproducible");
    assert_ne!(first, pseudonym("viewer-2"), "distinct ids do not collide");
    assert!(first.starts_with("anon-"), "pseudonym prefix missing");
}

#[test]
fn device_and_geo_buckets_map_fixed_values() {
    assert_eq!(bucket_device("iPhone 15"), "mobile", "iPhone mobile");
    assert_eq!(bucket_device("iPad Air"), "tablet", "iPad tablet");
    assert_eq!(bucket_device("MacBook Pro"), "desktop", "MacBook desktop");
    assert_eq!(bucket_geo("São Paulo, Brazil"), "South America", "Brazil bucket");
    assert_eq!(bucket_geo("Berlin, Germany"), "Europe", "Berlin bucket");
    assert_eq!(bucket_geo("unknown-place"), "Africa", "fallback bucket");
}

#[test]
fn view_counts_are_open_events() {
    let report = compute(&with_events(fixed_stream()));
    assert_eq!(field_num(&report, "views"), 3.0, "three opens in fixed stream");
}

#[test]
fn view_counts_sum_across_independent_event_sets() {
    let left = with_events(vec![
        event("open", "v1", 1.0, 0, 0),
        event("open", "v2", 2.0, 0, 0),
    ]);
    let right = with_events(vec![
        event("open", "v3", 3.0, 0, 0),
        event("open", "v4", 4.0, 0, 0),
        event("open", "v5", 5.0, 0, 0),
    ]);
    let mut combined_events = vec![
        event("open", "v1", 1.0, 0, 0),
        event("open", "v2", 2.0, 0, 0),
    ];
    combined_events.extend(vec![
        event("open", "v3", 3.0, 0, 0),
        event("open", "v4", 4.0, 0, 0),
        event("open", "v5", 5.0, 0, 0),
    ]);
    let both = with_events(combined_events);
    assert_eq!(field_num(&compute(&left), "views"), 2.0, "left view count");
    assert_eq!(field_num(&compute(&right), "views"), 3.0, "right view count");
    assert_eq!(field_num(&compute(&both), "views"), 5.0, "combined view count");
}

#[test]
fn unique_viewers_dedupe_repeated_opens_without_rows() {
    let report = compute(&with_events(fixed_stream()));
    assert_eq!(field_num(&report, "views"), 3.0, "opens counted");
    assert_eq!(field_num(&report, "uniqueViewers"), 2.0, "revisits deduped");
    assert!(field_num(&report, "views") > field_num(&report, "uniqueViewers"), "dedupe had effect");
}

#[test]
fn seeded_fixture_yields_twenty_viewers_and_twenty_three_opens() {
    let report = compute(&seeded());
    assert_eq!(field_num(&report, "views"), 23.0, "20 opens plus 3 revisits");
    assert_eq!(field_num(&report, "uniqueViewers"), 20.0, "twenty seeded viewers");
}

#[test]
fn per_slide_engagement_sums_seeded_stream() {
    let report = compute(&seeded());
    let per_slide = rows_of(&report, "perSlide");
    let entered: f64 = per_slide.iter().map(|row| field_num(row, "entered")).sum();
    assert_eq!(per_slide.len(), SLIDE_COUNT as usize, "perSlide length");
    assert_eq!(entered, 134.0, "entered total drifted");
    assert_eq!(field_num(&report, "dropOffSlide"), 3.0, "drop-off slide");
    assert_eq!(field_num(&report, "dropOffCount"), 5.0, "drop-off count");
}

#[test]
fn completion_rate_and_privacy_buckets_are_stable() {
    let report = compute(&seeded());
    let devices = match report.get("deviceBuckets").cloned() {
        Some(value) => value,
        None => json!({}),
    };
    let geo = match report.get("geoBuckets").cloned() {
        Some(value) => value,
        None => json!({}),
    };
    assert_eq!(field_num(&report, "completedViewers"), 12.0, "completed viewers");
    assert_eq!(field_num(&report, "completionRate"), 60.0, "completion rate");
    assert_eq!(field_num(&devices, "mobile"), 11.0, "mobile buckets");
    assert_eq!(field_num(&devices, "tablet"), 3.0, "tablet buckets");
    assert_eq!(field_num(&devices, "desktop"), 6.0, "desktop buckets");
    assert_eq!(field_num(&geo, "North America"), 7.0, "North America buckets");
    assert_eq!(field_num(&geo, "Europe"), 6.0, "Europe buckets");
    let geo_total: f64 = match geo.as_object() {
        Some(obj) => obj.values().map(|value| num_value(Some(value), 0.0)).sum(),
        None => 0.0,
    };
    assert_eq!(geo_total, 20.0, "geo buckets sum to viewer count");
}

#[test]
fn first_and_last_view_labels_come_from_stream() {
    let report = compute(&with_events(fixed_stream()));
    let first = field_text(&report, "firstView");
    let last = field_text(&report, "lastView");
    assert!(!first.is_empty() && !last.is_empty(), "view labels non-empty");
    assert_eq!(first, date_label(BASE_TS), "first view label");
    assert_eq!(last, date_label(BASE_TS + 2000.0), "last view label");
    assert_ne!(first, last, "last view advanced");
}

#[test]
fn empty_state_produces_finite_zero_percentages() {
    let report = compute(&fresh_state());
    assert_eq!(field_num(&report, "views"), 0.0, "empty views");
    assert_eq!(field_num(&report, "uniqueViewers"), 0.0, "empty unique viewers");
    let rate = field_num(&report, "completionRate");
    assert_eq!(rate, 0.0, "empty completion rate");
    assert!(rate.is_finite(), "empty completion rate finite");
    assert_eq!(field_num(&report, "dropOffCount"), 0.0, "empty drop-off count");
    assert_eq!(field_text(&report, "firstView"), "", "empty first view");
    assert_eq!(field_text(&report, "lastView"), "", "empty last view");
    for row in rows_of(&report, "perSlide") {
        let avg = field_num(row, "avgDwellMs");
        assert_eq!(avg, 0.0, "empty avgDwellMs zero");
        assert!(avg.is_finite(), "avgDwellMs finite");
    }
}

#[test]
fn dwell_averages_are_rounded_and_finite_for_fixed_stream() {
    let report = compute(&with_events(fixed_stream()));
    let per_slide = rows_of(&report, "perSlide");
    let slide0 = per_slide.first();
    let slide1 = per_slide.get(1);
    if let Some(row) = slide0 {
        assert_eq!(field_num(row, "dwellMs"), 1000.0, "slide 0 dwell aggregated");
        assert_eq!(field_num(row, "avgDwellMs"), 1000.0, "slide 0 avg dwell");
    } else {
        assert!(false, "slide 0 row present");
    }
    if let Some(row) = slide1 {
        assert_eq!(field_num(row, "entered"), 1.0, "slide 1 entered");
        assert_eq!(field_num(row, "exits"), 0.0, "slide 1 exits");
    } else {
        assert!(false, "slide 1 row present");
    }
}

#[test]
fn fixed_synthetic_stream_produces_byte_identical_report() {
    let state = with_events(fixed_stream());
    let first = json_string(&compute(&state));
    let second = json_string(&compute(&state));
    assert_eq!(first, second, "report stable between identical runs");
    assert_eq!(
        json_string(&compute(&seeded())),
        json_string(&compute(&seeded())),
        "seeded report reproducible"
    );
}

#[test]
fn summary_csv_has_header_and_one_row_per_slide() {
    let csv = csv_summary(&compute(&seeded()));
    let trimmed = csv.trim();
    let lines: Vec<&str> = trimmed.split('\n').collect();
    assert_eq!(lines.len(), SLIDE_COUNT as usize + 1, "summary CSV row count");
    let header = match lines.first() {
        Some(line) => *line,
        None => "",
    };
    for label in ["slide", "entered", "dwell_ms", "avg_dwell_ms", "exits"] {
        assert!(header.contains(label), "summary header missing {label}");
    }
}

#[test]
fn anonymised_viewer_csv_omits_contacts_and_uses_pseudonyms() {
    let state = seeded();
    let csv = csv_viewers(&state, Some(true));
    assert!(!csv.contains("@example.test"), "raw contact leaked into anonymised CSV");
    assert!(csv.contains("anon-"), "pseudonyms missing from anonymised CSV");
    let raw = csv_viewers(&state, Some(false));
    assert!(raw.contains("@example.test"), "raw export lost contact column");
}

#[test]
fn prune_removes_only_events_older_than_retention_cutoff() {
    let day = 86_400_000.0;
    let mut state = fresh_state();
    if let Some(options) = state.get_mut("options").and_then(Value::as_object_mut) {
        options.insert("retentionDays".to_string(), json!(1));
    }
    if let Some(obj) = state.as_object_mut() {
        obj.insert(
            "events".to_string(),
            json!([
                event("open", "v1", 1000.0, 0, 0),
                event("open", "v2", 1000.0 + day + 1.0, 0, 0)
            ]),
        );
    }
    let removed = prune(&mut state, 1000.0 + day + 100.0);
    assert_eq!(removed, 1, "one expired event removed");
    let events = rows_of(&state, "events");
    assert_eq!(events.len(), 1, "one event survives pruning");
    if let Some(row) = events.first() {
        assert_eq!(field_num(row, "ts"), 1000.0 + day + 1.0, "wrong event survived pruning");
    } else {
        assert!(false, "pruned event row present");
    }
}
