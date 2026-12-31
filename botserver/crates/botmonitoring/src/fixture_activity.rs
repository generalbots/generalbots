//! #4756 — scoped synthetic alert, snapshot, baseline and log activity.
//!
//! These records are in-memory sample data and never enter the live collector.

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    routing::{get, post},
    Extension, Json, Router,
};
use botsecurity_auth::auth_api::{AuthenticatedUser, Role};
use chrono::Utc;
use serde::{Deserialize, Serialize};
use std::{collections::HashMap, sync::{Arc, Mutex, OnceLock}};

use crate::fixture::MonitoringScope;

const FIXTURE_TIME: &str = "2026-12-20T09:00:00+00:00";

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FixtureAlertRule {
    pub id: String,
    pub name_key: String,
    pub name: String,
    pub event_type: String,
    pub severity: String,
    pub enabled: bool,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FixtureAlertEvent {
    pub id: String,
    pub rule_id: String,
    pub kind: String,
    pub title_key: String,
    pub message_key: String,
    pub title: String,
    pub message: String,
    pub severity: String,
    pub status: String,
    pub started_at: String,
    pub resolved_at: Option<String>,
    pub acted_at: Option<String>,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FixtureSnapshot {
    pub id: String,
    pub event_id: String,
    pub captured_at: String,
    pub label_key: String,
    pub label: String,
    pub has_image: bool,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct FixtureLog {
    pub id: String,
    pub at: String,
    pub level: String,
    pub service: String,
    pub message_key: String,
    pub message: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FixtureBaselineMetric {
    pub id: String,
    pub label_key: String,
    pub label: String,
    pub value: f64,
    pub unit: String,
    pub at: String,
    pub source: String,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct FixtureActivity {
    pub scope: MonitoringScope,
    pub generated_at: String,
    pub alert_rules: Vec<FixtureAlertRule>,
    pub alert_events: Vec<FixtureAlertEvent>,
    pub snapshots: Vec<FixtureSnapshot>,
    pub baseline_metrics: Vec<FixtureBaselineMetric>,
    pub logs: Vec<FixtureLog>,
}

fn store() -> &'static Mutex<HashMap<String, FixtureActivity>> {
    static STORE: OnceLock<Mutex<HashMap<String, FixtureActivity>>> = OnceLock::new();
    STORE.get_or_init(|| Mutex::new(HashMap::new()))
}

fn id(scope: &MonitoringScope, part: &str) -> String {
    let mut hash = 0xcbf2_9ce4_8422_2325u64;
    for byte in format!("{}:{part}", scope.key()).bytes() {
        hash ^= u64::from(byte);
        hash = hash.wrapping_mul(0x0000_0100_0000_01b3);
    }
    format!("sample-{hash:016x}")
}

pub fn seed(scope: &MonitoringScope) -> FixtureActivity {
    let key = scope.key();
    match store().lock() {
        Ok(mut guard) => guard.entry(key).or_insert_with(|| build(scope)).clone(),
        Err(error) => {
            log::warn!("monitoring activity fixture lock poisoned: {error}");
            build(scope)
        }
    }
}

fn build(scope: &MonitoringScope) -> FixtureActivity {
    let rule_id = id(scope, "alert-rule:latency");
    let firing_id = id(scope, "alert:firing");
    let resolved_id = id(scope, "alert:resolved");
    FixtureActivity {
        scope: scope.clone(),
        generated_at: FIXTURE_TIME.to_string(),
        alert_rules: vec![FixtureAlertRule {
            id: rule_id.clone(),
            name_key: "monitoring-fixture-rule-latency".to_string(),
            name: "Sample response time threshold".to_string(),
            event_type: "response_time".to_string(),
            severity: "warning".to_string(),
            enabled: true,
            source: "monitoring fixture".to_string(),
        }],
        alert_events: vec![
            FixtureAlertEvent {
                id: firing_id.clone(),
                rule_id: rule_id.clone(),
                kind: "latency-alert".to_string(),
                title_key: "monitoring-fixture-alert-firing-title".to_string(),
                message_key: "monitoring-fixture-alert-firing-message".to_string(),
                title: "Sample response time is elevated".to_string(),
                message: "Illustrative latency crossed the sample threshold.".to_string(),
                severity: "warning".to_string(),
                status: "firing".to_string(),
                started_at: FIXTURE_TIME.to_string(),
                resolved_at: None,
                acted_at: None,
                source: "monitoring fixture".to_string(),
            },
            FixtureAlertEvent {
                id: resolved_id,
                rule_id,
                kind: "disk-recovered".to_string(),
                title_key: "monitoring-fixture-alert-resolved-title".to_string(),
                message_key: "monitoring-fixture-alert-resolved-message".to_string(),
                title: "Sample disk threshold recovered".to_string(),
                message: "Illustrative disk usage returned below the sample threshold.".to_string(),
                severity: "info".to_string(),
                status: "resolved".to_string(),
                started_at: "2026-12-20T08:40:00+00:00".to_string(),
                resolved_at: Some("2026-12-20T08:55:00+00:00".to_string()),
                acted_at: None,
                source: "monitoring fixture".to_string(),
            },
        ],
        snapshots: vec![FixtureSnapshot {
            id: id(scope, "snapshot:firing"),
            event_id: firing_id,
            captured_at: FIXTURE_TIME.to_string(),
            label_key: "monitoring-fixture-snapshot-metadata".to_string(),
            label: "Sample snapshot metadata; no image is stored".to_string(),
            has_image: false,
            source: "monitoring fixture".to_string(),
        }],
        baseline_metrics: vec![
            FixtureBaselineMetric { id: id(scope, "baseline:cpu"), label_key: "monitoring-fixture-metric-cpu".to_string(), label: "CPU".to_string(), value: 42.0, unit: "%".to_string(), at: FIXTURE_TIME.to_string(), source: "monitoring fixture".to_string() },
            FixtureBaselineMetric { id: id(scope, "baseline:memory"), label_key: "monitoring-fixture-metric-memory".to_string(), label: "Memory".to_string(), value: 58.0, unit: "%".to_string(), at: FIXTURE_TIME.to_string(), source: "monitoring fixture".to_string() },
            FixtureBaselineMetric { id: id(scope, "baseline:disk"), label_key: "monitoring-fixture-metric-disk".to_string(), label: "Disk".to_string(), value: 36.0, unit: "%".to_string(), at: FIXTURE_TIME.to_string(), source: "monitoring fixture".to_string() },
        ],
        logs: vec![
            FixtureLog { id: id(scope, "log:warning"), at: FIXTURE_TIME.to_string(), level: "warn".to_string(), service: "sample-monitor".to_string(), message_key: "monitoring-fixture-log-firing".to_string(), message: "Sample response time threshold is firing.".to_string(), source: "monitoring fixture".to_string() },
            FixtureLog { id: id(scope, "log:resolved"), at: "2026-12-20T08:55:00+00:00".to_string(), level: "info".to_string(), service: "sample-monitor".to_string(), message_key: "monitoring-fixture-log-resolved".to_string(), message: "Sample disk threshold resolved.".to_string(), source: "monitoring fixture".to_string() },
        ],
    }
}

#[derive(Debug, Deserialize)]
struct AlertAction {
    action: String,
}

fn apply(scope: &MonitoringScope, event_id: &str, action: &str) -> Result<FixtureAlertEvent, StatusCode> {
    if !matches!(action, "acknowledge" | "silence") {
        return Err(StatusCode::BAD_REQUEST);
    }
    let mut guard = store().lock().map_err(|_| StatusCode::SERVICE_UNAVAILABLE)?;
    let activity = guard.entry(scope.key()).or_insert_with(|| build(scope));
    let event = activity.alert_events.iter_mut().find(|event| event.id == event_id).ok_or(StatusCode::NOT_FOUND)?;
    if event.status == action || (action == "acknowledge" && event.status == "acknowledged") || (action == "silence" && event.status == "silenced") {
        return Ok(event.clone());
    }
    if event.status != "firing" {
        return Err(StatusCode::CONFLICT);
    }
    event.status = if action == "acknowledge" { "acknowledged" } else { "silenced" }.to_string();
    event.acted_at = Some(Utc::now().to_rfc3339());
    Ok(event.clone())
}

async fn get_activity<S: crate::MonitoringState>(
    State(state): State<Arc<S>>,
    headers: HeaderMap,
    user: Option<Extension<AuthenticatedUser>>,
) -> Result<Json<FixtureActivity>, StatusCode> {
    let scope = MonitoringScope::verified(user.as_deref(), &headers, state.as_ref())?;
    Ok(Json(seed(&scope)))
}

async fn act_on_alert<S: crate::MonitoringState>(
    State(state): State<Arc<S>>,
    Path(event_id): Path<String>,
    headers: HeaderMap,
    user: Option<Extension<AuthenticatedUser>>,
    Json(action): Json<AlertAction>,
) -> Result<Json<FixtureAlertEvent>, StatusCode> {
    let Extension(user) = user.ok_or(StatusCode::UNAUTHORIZED)?;
    let scope = MonitoringScope::verified(Some(&user), &headers, state.as_ref())?;
    if !user.roles.iter().any(|role| matches!(role, Role::Admin | Role::SuperAdmin)) {
        return Err(StatusCode::FORBIDDEN);
    }
    apply(&scope, &event_id, &action.action).map(Json)
}

pub fn routes<S: crate::MonitoringState>() -> Router<Arc<S>> {
    Router::new()
        .route("/api/monitoring/live/fixture/activity", get(get_activity::<S>))
        .route("/api/monitoring/live/fixture/alerts/:event_id/action", post(act_on_alert::<S>))
}

#[cfg(test)]
pub fn forget(scope: &MonitoringScope) {
    if let Ok(mut guard) = store().lock() {
        guard.remove(&scope.key());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seed_has_deterministic_timeline_snapshot_logs_and_baselines() {
        let scope = MonitoringScope::new("sample-tenant", "main");
        forget(&scope);
        let first = seed(&scope);
        let second = seed(&scope);
        assert_eq!(first, second);
        assert_eq!(first.alert_rules.len(), 1);
        assert!(first.alert_rules[0].enabled);
        assert_eq!(first.alert_events.iter().map(|event| event.status.as_str()).collect::<Vec<_>>(), vec!["firing", "resolved"]);
        assert_eq!(first.snapshots.len(), 1);
        assert!(!first.snapshots[0].has_image);
        assert_eq!(first.logs.len(), 2);
        assert_eq!(first.baseline_metrics.len(), 3);
        assert!(first.alert_events.iter().all(|event| event.source == "monitoring fixture"));
    }

    #[test]
    fn fixture_actions_are_scoped_and_reject_resolved_events() {
        let one = MonitoringScope::new("sample-a", "main");
        let two = MonitoringScope::new("sample-b", "main");
        forget(&one);
        forget(&two);
        let event = seed(&one).alert_events[0].clone();
        assert_eq!(apply(&one, &event.id, "acknowledge").unwrap().status, "acknowledged");
        assert_eq!(seed(&two).alert_events[0].status, "firing");
        let other_branch = MonitoringScope::new("sample-a", "other");
        assert_eq!(apply(&other_branch, &event.id, "silence"), Err(StatusCode::NOT_FOUND));
        assert_eq!(seed(&other_branch).alert_events[0].status, "firing");
        assert_eq!(apply(&two, &event.id, "silence"), Err(StatusCode::NOT_FOUND));
        let resolved = seed(&one).alert_events[1].clone();
        assert_eq!(apply(&one, &resolved.id, "silence"), Err(StatusCode::CONFLICT));
    }
}
