//! #3385 — honest live snapshot for the Monitoring dashboard.
//!
//! The dashboard used to render decorative motion and hardcoded numbers even
//! when no sample had arrived. This endpoint reports one sample per tile with
//! its source, scope, observation time and freshness, so the client can show
//! `live`, `stale` or `unknown` instead of inventing zeros (or "healthy").

use axum::{extract::State, response::Json};
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::collections::HashMap;
use std::sync::Arc;

use super::real_time::Metric;
use super::{check_llm, check_otterio, check_postgres, check_redis, MonitoringState};

/// Background health collection runs every 30 s. Three missed rounds mean the
/// tile is stale, not healthy.
pub(super) const FRESHNESS_THRESHOLD_SECONDS: i64 = 90;

#[derive(Debug, Clone, Serialize)]
pub struct LiveSample {
    pub id: &'static str,
    pub label: &'static str,
    pub value: Option<f64>,
    pub text: Option<String>,
    pub unit: Option<&'static str>,
    pub source: &'static str,
    pub scope: &'static str,
    pub observed_at: Option<String>,
    pub age_seconds: Option<i64>,
    /// `live`, `stale` or `unknown`.
    pub status: &'static str,
    pub error: Option<String>,
}

#[derive(Debug, Serialize)]
pub struct LiveSnapshot {
    pub generated_at: String,
    pub freshness_threshold_seconds: i64,
    pub connection: &'static str,
    pub metrics: Vec<LiveSample>,
    pub services: Vec<LiveSample>,
    pub activity: Option<String>,
}

pub(super) async fn snapshot<S: MonitoringState>(
    State(state): State<Arc<S>>,
) -> Json<LiveSnapshot> {
    let live = build(state.as_ref(), Utc::now()).await;
    super::tile_history::record_snapshot(&live);
    Json(live)
}

/// One assembled snapshot. The drilldown endpoint reuses this so the tile it
/// opens is the same reading the dashboard shows, not a second sample.
pub(super) async fn build<S: MonitoringState>(state: &S, now: DateTime<Utc>) -> LiveSnapshot {
    let collector = state.metrics_collector();
    let metrics = collector.get_metrics().await;
    let by_name: HashMap<&str, &Metric> = metrics
        .iter()
        .map(|metric| (metric.name.as_str(), metric))
        .collect();

    let mut samples = Vec::new();
    samples.push(session_sample(state, now));
    samples.push(metric_sample(
        &by_name,
        "messages_total",
        "messages",
        "Messages",
        Some("count"),
        now,
    ));
    samples.push(metric_sample(
        &by_name,
        "system_average_latency_ms",
        "response_time",
        "Average response",
        Some("ms"),
        now,
    ));
    samples.push(metric_sample(
        &by_name,
        "system_cpu_usage_percent",
        "cpu",
        "CPU",
        Some("%"),
        now,
    ));
    samples.push(metric_sample(
        &by_name,
        "system_memory_usage_percent",
        "memory",
        "Memory",
        Some("%"),
        now,
    ));
    samples.push(metric_sample(
        &by_name,
        "system_disk_usage_percent",
        "disk",
        "Disk",
        Some("%"),
        now,
    ));

    LiveSnapshot {
        generated_at: now.to_rfc3339(),
        freshness_threshold_seconds: FRESHNESS_THRESHOLD_SECONDS,
        connection: "connected",
        activity: activity_text(&by_name, now),
        metrics: samples,
        services: service_samples(now),
    }
}

fn session_sample<S: MonitoringState>(state: &S, now: DateTime<Utc>) -> LiveSample {
    match state.active_session_sample() {
        Ok(count) => LiveSample {
            id: "sessions",
            label: "Active sessions",
            value: Some(count as f64),
            text: None,
            unit: Some("count"),
            source: "user_sessions (PostgreSQL)",
            scope: "workspace",
            observed_at: Some(now.to_rfc3339()),
            age_seconds: Some(0),
            status: "live",
            error: None,
        },
        Err(error) => LiveSample {
            id: "sessions",
            label: "Active sessions",
            value: None,
            text: None,
            unit: Some("count"),
            source: "user_sessions (PostgreSQL)",
            scope: "workspace",
            observed_at: None,
            age_seconds: None,
            status: "unknown",
            error: Some(error),
        },
    }
}

fn metric_sample(
    metrics: &HashMap<&str, &Metric>,
    metric_name: &str,
    id: &'static str,
    label: &'static str,
    unit: Option<&'static str>,
    now: DateTime<Utc>,
) -> LiveSample {
    let Some(metric) = metrics.get(metric_name) else {
        return LiveSample {
            id,
            label,
            value: None,
            text: None,
            unit,
            source: "MetricsCollector",
            scope: "server",
            observed_at: None,
            age_seconds: None,
            status: "unknown",
            error: Some(format!("no sample for {metric_name}")),
        };
    };
    let age = now.signed_duration_since(metric.updated_at).num_seconds();
    LiveSample {
        id,
        label,
        value: Some(metric.current_value),
        text: None,
        unit,
        source: "MetricsCollector",
        scope: "server",
        observed_at: Some(metric.updated_at.to_rfc3339()),
        age_seconds: Some(age),
        status: classify(Some(metric.updated_at), now),
        error: None,
    }
}

fn service_samples(now: DateTime<Utc>) -> Vec<LiveSample> {
    let checks: [(&'static str, &'static str, bool); 4] = [
        ("postgresql", "PostgreSQL", check_postgres()),
        ("valkey", "Valkey", check_redis()),
        ("otterio", "OtterIO", check_otterio()),
        ("llm", "LLM", check_llm()),
    ];
    checks
        .into_iter()
        .map(|(id, label, running)| service_sample(id, label, running, now))
        .collect()
}

fn service_sample(
    id: &'static str,
    label: &'static str,
    running: bool,
    now: DateTime<Utc>,
) -> LiveSample {
    LiveSample {
        id,
        label,
        value: None,
        text: Some(if running { "running" } else { "stopped" }.to_string()),
        unit: None,
        source: "TCP probe",
        scope: "host",
        observed_at: Some(now.to_rfc3339()),
        age_seconds: Some(0),
        status: if running { "live" } else { "offline" },
        error: if running {
            None
        } else {
            Some("connection refused".to_string())
        },
    }
}

fn activity_text(metrics: &HashMap<&str, &Metric>, now: DateTime<Utc>) -> Option<String> {
    let requests = metrics.get("system_requests_per_second")?;
    let errors = metrics.get("system_error_rate_percent")?;
    if classify(Some(requests.updated_at), now) != "live"
        || classify(Some(errors.updated_at), now) != "live"
    {
        return None;
    }
    Some(format!(
        "{:.1} req/s · {:.1}% errors",
        requests.current_value, errors.current_value
    ))
}

/// A sample is live only while it is inside the freshness window. A missing
/// sample is `unknown`; an old one is `stale` — never a zero.
pub(super) fn classify(observed: Option<DateTime<Utc>>, now: DateTime<Utc>) -> &'static str {
    match observed {
        None => "unknown",
        Some(at) => {
            let age = now.signed_duration_since(at).num_seconds();
            if age <= FRESHNESS_THRESHOLD_SECONDS {
                "live"
            } else {
                "stale"
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Duration;

    #[test]
    fn missing_samples_are_unknown_not_zero() {
        assert_eq!(classify(None, Utc::now()), "unknown");
    }

    #[test]
    fn fresh_samples_are_live_and_old_samples_are_stale() {
        let now = Utc::now();
        assert_eq!(classify(Some(now), now), "live");
        assert_eq!(
            classify(
                Some(now - Duration::seconds(FRESHNESS_THRESHOLD_SECONDS - 1)),
                now
            ),
            "live"
        );
        assert_eq!(
            classify(
                Some(now - Duration::seconds(FRESHNESS_THRESHOLD_SECONDS + 1)),
                now
            ),
            "stale"
        );
        assert_eq!(classify(Some(now - Duration::hours(2)), now), "stale");
    }

    #[test]
    fn service_failures_never_report_live() {
        let now = Utc::now();
        for (id, running) in [("postgresql", true), ("llm", false)] {
            let sample = service_sample(id, id, running, now);
            assert_eq!(sample.status == "live", running, "{id} status");
            assert_eq!(sample.error.is_some(), !running, "{id} error");
            assert_eq!(sample.source, "TCP probe");
            assert!(sample.observed_at.is_some());
        }
    }
}
