//! #4532/#4533 — confirmed Timeclock allocations consumed by Project actuals.
//!
//! An allocation ties one Tasks record to one employee's reconciled workday
//! minutes. Project only reads opaque identifiers plus workday/minutes/revision,
//! so attendance and employee data never leave Timeclock.

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

/// Lifecycle of a source allocation. Only `Confirmed` crosses into Project;
/// open shifts, breaks and unassigned time are deliberately excluded.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AllocationStatus {
    Confirmed,
    OpenShift,
    Break,
    Unassigned,
}

impl AllocationStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Confirmed => "confirmed",
            Self::OpenShift => "open_shift",
            Self::Break => "break",
            Self::Unassigned => "unassigned",
        }
    }

    pub fn from_db(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "confirmed" => Some(Self::Confirmed),
            "open_shift" => Some(Self::OpenShift),
            "break" => Some(Self::Break),
            "unassigned" => Some(Self::Unassigned),
            _ => None,
        }
    }
}

/// One revisioned allocation of a confirmed workday to a Tasks record.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct TimeclockAllocation {
    pub id: Uuid,
    pub branch_id: Uuid,
    pub source_task_id: Uuid,
    pub employee_id: Uuid,
    pub workday: NaiveDate,
    pub minutes: u32,
    pub revision: u64,
    pub status: AllocationStatus,
    pub updated_at: DateTime<Utc>,
}

/// Upsert payload for `/api/timeclock/allocations`.
#[derive(Debug, Clone, Deserialize)]
pub struct AllocationUpsertRequest {
    #[serde(default)]
    pub id: Option<Uuid>,
    pub source_task_id: Uuid,
    pub employee_id: Uuid,
    pub workday: NaiveDate,
    pub minutes: u32,
    #[serde(default)]
    pub revision: Option<u64>,
    #[serde(default)]
    pub status: Option<AllocationStatus>,
}

pub const MAX_WORKDAY_MINUTES: u32 = 24 * 60;

/// Validates the allocation contract before persistence. Returns a safe caller
/// message on refusal; no partial write happens.
pub fn validate_upsert(req: &AllocationUpsertRequest) -> Result<(u64, AllocationStatus), String> {
    if req.source_task_id.is_nil() {
        return Err("source_task_id is required".to_string());
    }
    if req.employee_id.is_nil() {
        return Err("employee_id is required".to_string());
    }
    if req.minutes > MAX_WORKDAY_MINUTES {
        return Err(format!(
            "minutes must be between 0 and {MAX_WORKDAY_MINUTES}"
        ));
    }
    let revision = req.revision.unwrap_or(1);
    if revision == 0 {
        return Err("revision must be at least 1".to_string());
    }
    Ok((revision, req.status.unwrap_or(AllocationStatus::Confirmed)))
}

/// Converts whole confirmed minutes to hours only at the Project boundary.
pub fn minutes_to_hours(minutes: u32) -> f32 {
    minutes as f32 / 60.0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn request() -> AllocationUpsertRequest {
        AllocationUpsertRequest {
            id: None,
            source_task_id: Uuid::from_u128(1),
            employee_id: Uuid::from_u128(2),
            workday: NaiveDate::from_ymd_opt(2026, 12, 14).unwrap_or(NaiveDate::MIN),
            minutes: 420,
            revision: Some(2),
            status: Some(AllocationStatus::Confirmed),
        }
    }

    #[test]
    fn validation_accepts_confirmed_workday_minutes() {
        let parsed = validate_upsert(&request());
        assert_eq!(parsed, Ok((2, AllocationStatus::Confirmed)));
        assert!((minutes_to_hours(390) - 6.5).abs() < 0.001);
    }

    #[test]
    fn validation_refuses_nil_identity_and_excessive_minutes() {
        let mut missing_source = request();
        missing_source.source_task_id = Uuid::nil();
        assert!(validate_upsert(&missing_source).is_err());

        let mut too_long = request();
        too_long.minutes = MAX_WORKDAY_MINUTES + 1;
        assert!(validate_upsert(&too_long).is_err());

        let mut zero_revision = request();
        zero_revision.revision = Some(0);
        assert!(validate_upsert(&zero_revision).is_err());
    }

    #[test]
    fn status_round_trips_through_storage_names() {
        for status in [
            AllocationStatus::Confirmed,
            AllocationStatus::OpenShift,
            AllocationStatus::Break,
            AllocationStatus::Unassigned,
        ] {
            assert_eq!(AllocationStatus::from_db(status.as_str()), Some(status));
        }
        assert_eq!(AllocationStatus::from_db("unknown"), None);
    }
}
