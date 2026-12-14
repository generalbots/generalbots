//! Unit tests for the per-tile drilldown helpers (#3551).

use super::*;
use chrono::Duration;

fn sample(id: &'static str, status: &'static str) -> LiveSample {
    LiveSample {
        id,
        label: "CPU",
        value: Some(12.0),
        text: None,
        unit: Some("%"),
        source: "MetricsCollector",
        scope: "server",
        observed_at: Some(Utc::now().to_rfc3339()),
        age_seconds: Some(0),
        status,
        error: None,
    }
}

fn reading(status: &str, value: Option<f64>) -> Reading {
    Reading {
        observed_at: (Utc::now() - Duration::seconds(5)).to_rfc3339(),
        status: status.to_string(),
        value,
        text: None,
        source: "MetricsCollector".to_string(),
        scope: "server".to_string(),
    }
}

#[test]
fn known_tiles_cover_every_rendered_node_and_nothing_else() {
    for id in [
        "sessions",
        "messages",
        "response_time",
        "cpu",
        "memory",
        "disk",
        "postgresql",
        "valkey",
        "otterio",
        "llm",
        "qdrant",
        "vault",
    ] {
        assert!(is_known_tile(id), "{id}");
    }
    assert!(!is_known_tile("botserver"));
    assert!(!is_known_tile(""));
}

#[test]
fn summary_counts_statuses_and_value_range() {
    let readings = vec![
        reading("live", Some(10.0)),
        reading("live", Some(20.0)),
        reading("stale", None),
        reading(tile_history::SAMPLED_STATUS, Some(30.0)),
    ];
    let summary = summary_of(&readings);
    assert_eq!(summary.reading_count, 4);
    assert_eq!(summary.live, 2);
    assert_eq!(summary.stale, 1);
    assert_eq!(summary.sampled, 1);
    assert_eq!(summary.value_count, 3);
    assert_eq!(summary.min, Some(10.0));
    assert_eq!(summary.max, Some(30.0));
    assert_eq!(summary.average, Some(20.0));
}

#[test]
fn trace_explains_an_unprobed_service_instead_of_pretending() {
    let summary = TileSummary::default();
    let trace = trace_for("qdrant", "2026-01-01T00:00:00+00:00", None, &summary);
    assert_eq!(trace.len(), 2);
    assert_eq!(trace[0].stage, "scope");
    assert!(trace[0].detail.contains("qdrant"));
    assert_eq!(trace[1].stage, "next");
}

#[test]
fn trace_records_observation_classification_and_history() {
    let sample = sample("cpu", "live");
    let summary = TileSummary {
        reading_count: 3,
        ..TileSummary::default()
    };
    let trace = trace_for("cpu", "2026-01-01T00:00:00+00:00", Some(&sample), &summary);
    let stages: Vec<&str> = trace.iter().map(|step| step.stage).collect();
    assert_eq!(stages, vec!["observe", "classify", "history"]);
    assert!(trace[1].detail.contains("window=90s"));
    assert!(trace[1].detail.contains("status=live"));
}

#[test]
fn a_live_tile_offers_logs_but_not_retry() {
    let live = sample("cpu", "live");
    let actions = actions_for(Some(&live));
    let ids: Vec<&str> = actions.iter().map(|action| action.id).collect();
    assert_eq!(ids, vec!["logs"]);

    let stale = sample("cpu", "stale");
    let ids: Vec<&str> = actions_for(Some(&stale))
        .iter()
        .map(|action| action.id)
        .collect();
    assert_eq!(ids, vec!["retry", "logs"]);
}

#[test]
fn an_unavailable_tile_points_at_diagnostics() {
    let ids: Vec<&str> = actions_for(None).iter().map(|action| action.id).collect();
    assert_eq!(ids, vec!["logs", "diagnostics"]);
}

#[test]
fn metrics_map_to_the_collector_series_they_read() {
    assert_eq!(metric_name_for("cpu"), Some("system_cpu_usage_percent"));
    assert_eq!(metric_name_for("messages"), Some("messages_total"));
    assert_eq!(metric_name_for("sessions"), None);
    assert_eq!(metric_name_for("valkey"), None);
}
