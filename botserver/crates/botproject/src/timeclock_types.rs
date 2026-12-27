//! #4533 — durable Project ↔ Timeclock link, contribution and apply contracts.
//!
//! Project stores only opaque source identifiers, workday, minutes/revision and
//! the reviewer who confirmed a link. Attendance punches, break notes, employee
//! identity and payroll fields never cross into Project.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Explicit, reviewer-confirmed link from one Tasks record to one Project
/// activity. Changing a link appends a new active record and keeps the prior
/// row as inactive history.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TimeclockSourceLink {
    pub source_task_id: Uuid,
    pub activity_id: Uuid,
    pub confirmed_by: Uuid,
    pub confirmed_by_name: String,
    pub confirmed_at: DateTime<Utc>,
    #[serde(default)]
    pub active: bool,
    #[serde(default)]
    pub deactivated_at: Option<DateTime<Utc>>,
}

/// Durable audit row for one source allocation revision applied to an
/// activity. It survives zero-minute corrections and link changes even when
/// the corresponding daily actual entry is replaced or removed.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TimeclockAppliedRecord {
    pub allocation_id: Uuid,
    pub source_task_id: Uuid,
    pub workday: NaiveDate,
    pub minutes: u32,
    pub revision: u64,
    pub applied_revision: u64,
    pub applied_by: Option<Uuid>,
    pub applied_at: DateTime<Utc>,
}

/// Request body for confirming an explicit source-task → activity link.
#[derive(Debug, Clone, Deserialize)]
pub struct ConfirmTimeclockLinkRequest {
    pub source_task_id: Uuid,
    pub activity_id: Uuid,
    #[serde(default)]
    pub base_revision: Option<u64>,
}

/// Request body for applying confirmed Timeclock contributions once.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct ApplyTimeclockActualsRequest {
    /// Limit the preview/apply to one workday. Omitted applies every confirmed
    /// linked workday returned by Timeclock.
    #[serde(default)]
    pub workday: Option<NaiveDate>,
    /// Optional project status date to validate and persist with the apply.
    #[serde(default)]
    pub status_date: Option<NaiveDate>,
    #[serde(default)]
    pub base_revision: Option<u64>,
}

/// Query string for the Project Timeclock preview.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct TimeclockPreviewQuery {
    #[serde(default)]
    pub workday: Option<NaiveDate>,
}

/// One aggregated row in the Project actuals review table. It intentionally
/// omits employee ids and attendance details.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TimeclockPreviewRow {
    pub workday: NaiveDate,
    pub activity_id: Uuid,
    pub activity_name: String,
    pub activity_wbs: String,
    /// Total existing actual hours already recorded for the activity on the
    /// workday (manual/imported plus any previously applied contribution).
    pub current_hours: f32,
    /// Hours contributed by source allocations already present on the row.
    pub applied_hours: f32,
    /// Confirmed source hours proposed for the activity/workday.
    pub confirmed_hours: f32,
    pub confirmed_minutes: u32,
    /// Current non-source hours plus the confirmed source contribution.
    pub proposed_total_hours: f32,
    pub allocation_count: usize,
    pub worker_count: usize,
    /// `ready`, `no_change` or `conflict`.
    pub status: String,
}

/// Confirmed work that has no active Project link yet. It stays in Tasks and is
/// only shown to an authorized project reviewer.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TimeclockUnassignedRow {
    pub source_task_id: Uuid,
    pub workday: NaiveDate,
    pub minutes: u32,
    pub revision: u64,
}

/// Unresolved mapping or reconciliation conflict shown only to reviewers.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TimeclockConflict {
    pub code: String,
    pub workday: Option<NaiveDate>,
    pub activity_id: Option<Uuid>,
    pub source_task_id: Option<Uuid>,
    pub message: String,
}

/// Preview payload returned by `GET /api/projects/:id/timeclock-actuals`.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct TimeclockPreview {
    pub project_id: Uuid,
    pub revision: u64,
    pub status_date: Option<NaiveDate>,
    pub can_review: bool,
    pub rows: Vec<TimeclockPreviewRow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub unassigned: Vec<TimeclockUnassignedRow>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub conflicts: Vec<TimeclockConflict>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub issues: Vec<crate::tracking::TrackingIssue>,
}
