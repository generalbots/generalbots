//! #3551 — per-tile drilldown: current reading, timestamped history, source
//! trace and the actions an operator can take from a tile.
//!
//! `GET /api/monitoring/live/tile/{id}` never guesses. A tile with no probe
//! reports `available: false` plus the reason, and an unprobed service
//! (Qdrant, Vault) is a known tile with an empty history instead of a 404 that
//! hides the gap.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::Json,
};
use chrono::{DateTime, Utc};
use serde::Serialize;
use std::sync::Arc;

use super::live_snapshot::{self, LiveSample, FRESHNESS_THRESHOLD_SECONDS};
use super::tile_history::{self, Reading, Transition};
use super::MonitoringState;

#[derive(Debug, Serialize)]
pub struct TileDrilldown {
    pub id: String,
    pub label: String,
    /// False when no probe or collector sample backs this tile.
    pub available: bool,
    pub generated_at: String,
    pub freshness_threshold_seconds: i64,
    pub window_seconds: i64,
    pub sample: Option<LiveSample>,
    pub summary: TileSummary,
    pub readings: Vec<Reading>,
    pub transitions: Vec<Transition>,
    pub trace: Vec<TraceStep>,
    pub actions: Vec<TileAction>,
}

#[derive(Debug, Default, Serialize)]
pub struct TileSummary {
    pub reading_count: usize,
    pub value_count: usize,
    pub live: usize,
    pub stale: usize,
    pub unknown: usize,
    pub offline: usize,
    pub sampled: usize,
    pub min: Option<f64>,
    pub max: Option<f64>,
    pub average: Option<f64>,
}

#[derive(Debug, Serialize)]
pub struct TraceStep {
    pub at: String,
    /// `observe`, `classify`, `error`, `history`, `scope` or `next`.
    pub stage: &'static str,
    pub detail: String,
}

#[derive(Debug, Serialize)]
pub struct TileAction {
    pub id: &'static str,
    pub label_key: &'static str,
    /// Suite panel to reveal: `logs` or `health`. `None` means the action is
    /// handled by the tile script itself (retry).
    pub target: Option<&'static str>,
}

pub(super) async fn tile<S: MonitoringState>(
    Path(id): Path<String>,
    State(state): State<Arc<S>>,
) -> Result<Json<TileDrilldown>, StatusCode> {
    if !is_known_tile(&id) {
        return Err(StatusCode::NOT_FOUND);
    }

    let now = Utc::now();
    let snapshot = live_snapshot::build(&state, now).await;
    tile_history::record_snapshot(&snapshot);

    let sample = snapshot
        .metrics
        .iter()
        .chain(snapshot.services.iter())
        .find(|sample| sample.id == id)
        .cloned();

    let mut readings = tile_history::recent(&id);
    match metric_name_for(&id) {
        Some(metric_name) => {
            if let Some(metric) = state.metrics_collector().get_metric(metric_name).await {
                readings = tile_history::merge(
                    readings,
                    tile_history::sampled_readings(&metric, now),
                    now,
                );
            }
        }
        None => {}
    }

    let summary = summary_of(&readings);
    let transitions = tile_history::transitions(&readings);
    let trace = trace_for(&id, &snapshot.generated_at, sample.as_ref(), &summary);
    let actions = actions_for(sample.as_ref());
    let label = match sample.as_ref() {
        Some(sample) => sample.label.to_string(),
        None => default_label(&id).to_string(),
    };

    Ok(Json(TileDrilldown {
        id,
        label,
        available: sample.is_some(),
        generated_at: snapshot.generated_at,
        freshness_threshold_seconds: FRESHNESS_THRESHOLD_SECONDS,
        window_seconds: tile_history::WINDOW_SECONDS,
        sample,
        summary,
        readings,
        transitions,
        trace,
        actions,
    }))
}

fn is_known_tile(id: &str) -> bool {
    matches!(
        id,
        "sessions"
            | "messages"
            | "response_time"
            | "cpu"
            | "memory"
            | "disk"
            | "postgresql"
            | "valkey"
            | "otterio"
            | "llm"
            | "qdrant"
            | "vault"
    )
}

fn metric_name_for(id: &str) -> Option<&'static str> {
    match id {
        "messages" => Some("messages_total"),
        "response_time" => Some("system_average_latency_ms"),
        "cpu" => Some("system_cpu_usage_percent"),
        "memory" => Some("system_memory_usage_percent"),
        "disk" => Some("system_disk_usage_percent"),
        _ => None,
    }
}

fn default_label(id: &str) -> &'static str {
    match id {
        "qdrant" => "Qdrant",
        "vault" => "Vault",
        "postgresql" => "PostgreSQL",
        "valkey" => "Valkey",
        "otterio" => "OtterIO",
        "llm" => "LLM",
        _ => "—",
    }
}

fn describe(sample: &LiveSample) -> String {
    match (sample.value, sample.text.as_deref()) {
        (Some(value), _) => format!("value={value}"),
        (None, Some(text)) => format!("text={text}"),
        (None, None) => "value=—".to_string(),
    }
}

fn trace_for(
    id: &str,
    generated_at: &str,
    sample: Option<&LiveSample>,
    summary: &TileSummary,
) -> Vec<TraceStep> {
    let mut trace = Vec::new();
    match sample {
        Some(sample) => {
            let observed = sample
                .observed_at
                .clone()
                .unwrap_or_else(|| generated_at.to_string());
            trace.push(TraceStep {
                at: observed,
                stage: "observe",
                detail: format!(
                    "{} · {} · {}",
                    sample.source,
                    sample.scope,
                    describe(sample)
                ),
            });
            let age = match sample.age_seconds {
                Some(age) => age.to_string(),
                None => "—".to_string(),
            };
            trace.push(TraceStep {
                at: generated_at.to_string(),
                stage: "classify",
                detail: format!(
                    "age={age}s window={FRESHNESS_THRESHOLD_SECONDS}s status={}",
                    sample.status
                ),
            });
            if let Some(error) = sample.error.as_deref() {
                trace.push(TraceStep {
                    at: generated_at.to_string(),
                    stage: "error",
                    detail: error.to_string(),
                });
            }
            trace.push(TraceStep {
                at: generated_at.to_string(),
                stage: "history",
                detail: format!(
                    "readings={} window={}s",
                    summary.reading_count,
                    tile_history::WINDOW_SECONDS
                ),
            });
        }
        None => {
            trace.push(TraceStep {
                at: generated_at.to_string(),
                stage: "scope",
                detail: format!("no probe registered for {id}"),
            });
            trace.push(TraceStep {
                at: generated_at.to_string(),
                stage: "next",
                detail: "open diagnostics or register a probe".to_string(),
            });
        }
    }
    trace
}

fn actions_for(sample: Option<&LiveSample>) -> Vec<TileAction> {
    let mut actions = Vec::new();
    let needs_retry = match sample {
        Some(sample) => sample.status != "live",
        None => false,
    };
    if needs_retry {
        actions.push(TileAction {
            id: "retry",
            label_key: "monitoring-tile-action-retry",
            target: None,
        });
    }
    actions.push(TileAction {
        id: "logs",
        label_key: "monitoring-tile-action-logs",
        target: Some("logs"),
    });
    let needs_diagnostics = match sample {
        Some(sample) => sample.status == "unknown" || sample.status == "offline",
        None => true,
    };
    if needs_diagnostics {
        actions.push(TileAction {
            id: "diagnostics",
            label_key: "monitoring-tile-action-diagnostics",
            target: Some("health"),
        });
    }
    actions
}

fn summary_of(readings: &[Reading]) -> TileSummary {
    let mut summary = TileSummary::default();
    let mut total = 0.0;
    for reading in readings {
        summary.reading_count += 1;
        match reading.status.as_str() {
            "live" => summary.live += 1,
            "stale" => summary.stale += 1,
            "unknown" => summary.unknown += 1,
            "offline" => summary.offline += 1,
            tile_history::SAMPLED_STATUS => summary.sampled += 1,
            _ => {}
        }
        if let Some(value) = reading.value {
            summary.min = Some(match summary.min {
                Some(min) => min.min(value),
                None => value,
            });
            summary.max = Some(match summary.max {
                Some(max) => max.max(value),
                None => value,
            });
            total += value;
            summary.value_count += 1;
        }
    }
    if summary.value_count > 0 {
        summary.average = Some(total / summary.value_count as f64);
    }
    summary
}

#[cfg(test)]
mod tests {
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
}
