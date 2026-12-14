//! Connection setup readiness for the Integrations pane (#3523).
//!
//! The setup pane walks an operator from the permission review to a verified
//! first sync. Every step is derived from evidence the server already holds:
//! the connection row, its sanitized audit events and the branch's transfer
//! jobs. The pane never treats a granted sign-in as an import: a dry run is a
//! preview, and only a finished, non-dry import can verify the first sync.
//!
//! Nothing here contacts a provider. A provider that has no file transfer
//! surface reports `not_applicable` instead of pretending a sync was verified.

use chrono::{DateTime, Utc};
use serde::Serialize;
use uuid::Uuid;

use crate::models::{ConnectionEvent, ConnectionRecord};

/// Audit event written when an operator confirms the permission review.
pub const PERMISSIONS_REVIEWED_EVENT: &str = "connection.permissions_reviewed";

/// Which transfer provider (if any) proves a first sync for a catalog provider.
pub fn transfer_provider(provider: &str) -> Option<&'static str> {
    match provider.trim().to_ascii_lowercase().as_str() {
        "drive" | "gdrive" | "google_drive" | "google-drive" => Some("gdrive"),
        "onedrive" | "microsoft_drive" | "microsoft-drive" => Some("onedrive"),
        "sharepoint" => Some("sharepoint"),
        _ => None,
    }
}

/// Review state of the connector's permission set.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PermissionReview {
    pub reviewed: bool,
    pub reviewed_at: Option<DateTime<Utc>>,
    pub granted_scopes: Vec<String>,
}

/// Last credential-shape test. A test proves the stored envelope is usable;
/// it does not prove provider access or that anything was imported.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ConnectionTest {
    pub status: Option<String>,
    pub tested_at: Option<DateTime<Utc>>,
    pub passed: bool,
}

/// The facts of one transfer job the setup summary needs.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct JobFacts {
    pub id: Uuid,
    pub status: String,
    pub destination: String,
    pub total: i64,
    pub imported: i64,
    pub skipped: i64,
    pub failed: i64,
    pub dry_run: bool,
    pub updated_at: DateTime<Utc>,
}

/// First-sync evidence: a preview, a finished import, or an honest gap.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FirstSync {
    pub state: String,
    pub supported: bool,
    pub job_id: Option<Uuid>,
    pub destination: Option<String>,
    pub dry_run: bool,
    pub total: i64,
    pub imported: i64,
    pub skipped: i64,
    pub failed: i64,
    pub unresolved: i64,
    pub can_retry: bool,
    pub retry_url: Option<String>,
    pub target_url: Option<String>,
    pub updated_at: Option<DateTime<Utc>>,
}

/// One visible step in the setup pane.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SetupStep {
    pub id: &'static str,
    pub state: &'static str,
    pub detail: String,
}

/// The latest failed audit event, already stripped of credential material.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct LatestError {
    pub message: String,
    pub at: Option<DateTime<Utc>>,
}

/// Full setup status returned by the setup endpoint.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct SetupStatus {
    pub connection_id: Uuid,
    pub provider: String,
    pub auth_kind: String,
    pub permissions: PermissionReview,
    pub test: ConnectionTest,
    pub target: Option<String>,
    pub first_sync: FirstSync,
    pub steps: Vec<SetupStep>,
    pub latest_error: Option<LatestError>,
}

fn reviewed_at(events: &[ConnectionEvent]) -> Option<DateTime<Utc>> {
    events
        .iter()
        .filter(|event| {
            event.event_type == PERMISSIONS_REVIEWED_EVENT && event.outcome == "ok"
        })
        .map(|event| event.created_at)
        .max()
}

fn latest_error(events: &[ConnectionEvent]) -> Option<LatestError> {
    events
        .iter()
        .filter(|event| event.outcome == "failed" || event.outcome == "denied")
        .max_by_key(|event| event.created_at)
        .map(|event| {
            let detail = event
                .metadata
                .get("outcome_detail")
                .and_then(|value| value.as_str())
                .filter(|value| !value.trim().is_empty())
                .unwrap_or("The last connection attempt did not complete.");
            LatestError {
                message: detail.to_string(),
                at: Some(event.created_at),
            }
        })
}

fn target_from_configuration(configuration: &serde_json::Value) -> Option<String> {
    let object = configuration.as_object()?;
    let bucket = object
        .get("destination_bucket")
        .or_else(|| object.get("target_bucket"))
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty())?;
    let prefix = object
        .get("destination_prefix")
        .or_else(|| object.get("target_prefix"))
        .and_then(|value| value.as_str())
        .map(str::trim)
        .filter(|value| !value.is_empty());
    Some(match prefix {
        Some(prefix) => format!("{bucket}/{prefix}"),
        None => bucket.to_string(),
    })
}

fn first_sync_for(provider: &str, job: Option<&JobFacts>) -> FirstSync {
    let supported = transfer_provider(provider).is_some();
    let Some(job) = job else {
        return FirstSync {
            state: if supported { "not_started" } else { "not_applicable" }.to_string(),
            supported,
            job_id: None,
            destination: None,
            dry_run: false,
            total: 0,
            imported: 0,
            skipped: 0,
            failed: 0,
            unresolved: 0,
            can_retry: false,
            retry_url: None,
            target_url: None,
            updated_at: None,
        };
    };

    let status = job.status.as_str();
    let state = if job.dry_run && status == "completed" {
        "preview_ready"
    } else if matches!(status, "running" | "queued" | "scheduled") {
        "running"
    } else if status == "completed" && job.failed <= 0 {
        "verified"
    } else if matches!(status, "partial" | "conflict") || (status == "completed" && job.failed > 0) {
        "partial"
    } else if status == "failed" {
        "failed"
    } else if matches!(status, "paused" | "cancelled") {
        "paused"
    } else {
        "not_started"
    };
    let unresolved = job.failed.max(0);
    let can_retry = !job.dry_run && matches!(state, "partial" | "failed") && !job.id.is_nil();
    FirstSync {
        state: state.to_string(),
        supported,
        job_id: Some(job.id),
        destination: Some(job.destination.clone()).filter(|value| !value.is_empty()),
        dry_run: job.dry_run,
        total: job.total,
        imported: job.imported,
        skipped: job.skipped,
        failed: job.failed,
        unresolved,
        can_retry,
        retry_url: can_retry.then(|| format!("/api/transfers/{}/retry", job.id)),
        target_url: Some("/drive".to_string()),
        updated_at: Some(job.updated_at),
    }
}

fn step(id: &'static str, state: &'static str, detail: impl Into<String>) -> SetupStep {
    SetupStep {
        id,
        state,
        detail: detail.into(),
    }
}

/// Build the setup status from server-side evidence.
pub fn derive(
    record: &ConnectionRecord,
    events: &[ConnectionEvent],
    job: Option<&JobFacts>,
) -> SetupStatus {
    let reviewed = reviewed_at(events);
    let permissions = PermissionReview {
        reviewed: reviewed.is_some(),
        reviewed_at: reviewed,
        granted_scopes: record.granted_scopes.clone(),
    };
    let status = record
        .last_test_status
        .as_deref()
        .map(str::to_ascii_lowercase);
    let passed = status
        .as_deref()
        .is_some_and(|value| matches!(value, "ok" | "success" | "verified" | "passed" | "ready"));
    let test = ConnectionTest {
        status: status.clone(),
        tested_at: record.last_tested_at,
        passed,
    };
    let target = job
        .map(|job| job.destination.clone())
        .filter(|value| !value.is_empty())
        .or_else(|| target_from_configuration(&record.configuration));
    let first_sync = first_sync_for(&record.provider_slug, job);

    let mut steps = vec![
        step(
            "permissions",
            if permissions.reviewed { "done" } else { "action" },
            if permissions.reviewed {
                "Permissions were reviewed by this operator."
            } else {
                "Review the required permissions before the first sync."
            },
        ),
        step(
            "target",
            if target.is_some() { "done" } else { "action" },
            match target.as_deref() {
                Some(target) => format!("First sync writes to {target}."),
                None => "Choose a destination in the Files tab.".to_string(),
            },
        ),
        step(
            "test",
            if passed {
                "done"
            } else if status.as_deref() == Some("failed") {
                "failed"
            } else {
                "action"
            },
            match (&status, passed) {
                (Some(status), true) => format!("Credential envelope is {status}; provider access is proven by the first sync."),
                (Some(_), false) => "The last credential test failed. Retest after correcting it.".to_string(),
                (None, _) => "Test the stored credentials before the first import.".to_string(),
            },
        ),
        step(
            "first_sync",
            match first_sync.state.as_str() {
                "verified" => "done",
                "partial" | "failed" | "preview_ready" | "running" => "action",
                "not_applicable" => "unavailable",
                _ => "pending",
            },
            match first_sync.state.as_str() {
                "verified" => format!(
                    "First sync verified: {} imported, {} skipped, {} failed.",
                    first_sync.imported, first_sync.skipped, first_sync.failed
                ),
                "partial" => format!(
                    "Partial sync: {} imported, {} failed, {} skipped. Retry only the unresolved items.",
                    first_sync.imported, first_sync.failed, first_sync.skipped
                ),
                "failed" => "The first sync failed. Retry after correcting the reported error.".to_string(),
                "preview_ready" => format!(
                    "Dry run planned {} items. Nothing has been written yet.",
                    first_sync.total
                ),
                "running" => "The first sync is running; counts update as items finish.".to_string(),
                "paused" => "The first sync is paused. Resume or retry it in Jobs.".to_string(),
                "not_applicable" => "This connector has no file sync. Test it and run its actions instead.".to_string(),
                _ => "Start the first import to verify the target.".to_string(),
            },
        ),
    ];
    if first_sync.state == "not_applicable" {
        steps.retain(|entry| entry.id != "target" && entry.id != "first_sync");
    }

    SetupStatus {
        connection_id: record.id,
        provider: record.provider_slug.clone(),
        auth_kind: record.auth_kind.clone(),
        permissions,
        test,
        target,
        first_sync,
        steps,
        latest_error: latest_error(events),
    }
}

#[cfg(test)]
#[path = "setup_tests.rs"]
mod tests;
