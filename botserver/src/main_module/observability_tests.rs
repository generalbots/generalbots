//! The per-replica request accounting (#3165), proven without a collector.

use super::*;
use botcore::shared::analytics::Metric;
use std::collections::HashMap;

fn sample(name: &str, status: &str, seconds_ago: i64) -> Metric {
    let mut labels = HashMap::new();
    labels.insert("route".to_string(), "/api/ready".to_string());
    labels.insert("status".to_string(), status.to_string());
    Metric {
        name: name.to_string(),
        value: 12.0,
        labels,
        timestamp: chrono::Utc::now() - chrono::Duration::seconds(seconds_ago),
    }
}

#[test]
fn only_the_window_is_counted_and_only_5xx_are_errors() {
    let now = chrono::Utc::now();
    let since = now - chrono::Duration::seconds(60);
    let metrics = vec![
        sample("http_request_duration_ms", "200", 5),
        sample("http_request_duration_ms", "404", 10),
        sample("http_request_duration_ms", "503", 20),
        sample("http_request_duration_ms", "200", 300),
        sample("office_recalc_duration_ms", "200", 5),
    ];
    let (total, errors) = count_requests(&metrics, since);
    assert_eq!(
        total, 3,
        "three samples inside the minute, one other metric ignored"
    );
    assert_eq!(errors, 1, "only the 5xx is an error");
}

#[test]
fn an_empty_window_is_zero_not_a_division_by_zero() {
    let (total, errors) = count_requests(&[], chrono::Utc::now());
    assert_eq!((total, errors), (0, 0));
}

#[test]
fn the_replica_label_is_stable_and_names_the_host_and_process() {
    let first = replica_id();
    assert_eq!(first, replica_id());
    assert!(first.ends_with(&std::process::id().to_string()), "{first}");
    assert!(!first.is_empty());
}
