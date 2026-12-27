//! API contracts for the Timeclock workday allocation view (#4532).

use axum::http::StatusCode;
use chrono::NaiveDate;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::allocation::AllocationStatus;

/// Allocation access state for the signed-in worker.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AllocationAccess {
    pub can_allocate: bool,
    pub reason_code: Option<String>,
    pub message_key: Option<String>,
    pub message: Option<String>,
}

impl AllocationAccess {
    pub fn allowed() -> Self {
        Self {
            can_allocate: true,
            reason_code: None,
            message_key: None,
            message: None,
        }
    }

    pub fn unavailable(code: &str, message_key: &str, message: &str) -> Self {
        Self {
            can_allocate: false,
            reason_code: Some(code.to_string()),
            message_key: Some(message_key.to_string()),
            message: Some(message.to_string()),
        }
    }
}

/// One task aggregate in the reconciled workday.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskAllocationRow {
    pub task_id: Uuid,
    pub title: Option<String>,
    pub project_id: Option<Uuid>,
    pub minutes: u32,
    pub status: AllocationStatus,
    pub provisional: bool,
}

/// The task currently receiving work, if any.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct RunningTask {
    pub task_id: Uuid,
    pub title: Option<String>,
    pub project_id: Option<Uuid>,
    pub available: bool,
}

/// Reconciled view of one employee workday, shared by Timeclock and Tasks.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct WorkdayView {
    pub employee_id: Option<Uuid>,
    pub workday: Option<NaiveDate>,
    pub revision: u64,
    pub status: String,
    pub open: bool,
    pub clocked_in: bool,
    pub on_break: bool,
    pub worked_minutes: i64,
    pub break_minutes: i64,
    pub assigned_minutes: u32,
    pub unassigned_minutes: u32,
    pub allocations: Vec<TaskAllocationRow>,
    pub running_task: Option<RunningTask>,
    pub can_allocate: bool,
    pub allocation_reason_code: Option<String>,
    pub allocation_message_key: Option<String>,
    pub allocation_message: Option<String>,
    pub pending: bool,
}

impl WorkdayView {
    pub fn empty(access: AllocationAccess, workday: Option<NaiveDate>) -> Self {
        Self {
            employee_id: None,
            workday,
            revision: 1,
            status: "unassigned".to_string(),
            open: false,
            clocked_in: false,
            on_break: false,
            worked_minutes: 0,
            break_minutes: 0,
            assigned_minutes: 0,
            unassigned_minutes: 0,
            allocations: Vec::new(),
            running_task: None,
            can_allocate: access.can_allocate,
            allocation_reason_code: access.reason_code,
            allocation_message_key: access.message_key,
            allocation_message: access.message,
            pending: false,
        }
    }
}

/// One branch-scoped task the worker may select.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskOption {
    pub task_id: Uuid,
    pub title: String,
    pub project_id: Option<Uuid>,
    pub status: String,
}

/// Start/switch/stop request for the active workday allocation.
#[derive(Debug, Clone, Deserialize, Default)]
pub struct TaskAllocationRequest {
    #[serde(default)]
    pub employee_id: Option<Uuid>,
    #[serde(default)]
    pub task_id: Option<Uuid>,
    #[serde(default)]
    pub workday: Option<NaiveDate>,
    #[serde(default)]
    pub source_event_id: Option<Uuid>,
    #[serde(default)]
    pub expected_revision: Option<u64>,
}

/// Result confirming the previous and new task state in one response.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskAllocationOutcome {
    pub previous_task_id: Option<Uuid>,
    pub current_task: Option<RunningTask>,
    pub idempotent: bool,
    pub changed: bool,
    pub pending: bool,
    pub workday: WorkdayView,
}

/// Safe refusal returned by the workday endpoints.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllocationError {
    pub status: StatusCode,
    pub code: String,
    pub message_key: &'static str,
    pub message: String,
}

impl AllocationError {
    pub fn new(
        status: StatusCode,
        code: &str,
        message_key: &'static str,
        message: &str,
    ) -> Self {
        Self {
            status,
            code: code.to_string(),
            message_key,
            message: message.to_string(),
        }
    }

    pub fn internal(context: &str, error: impl std::fmt::Display) -> Self {
        log::warn!("timeclock allocation {context} failed: {error}");
        Self::new(
            StatusCode::INTERNAL_SERVER_ERROR,
            "internal_error",
            "timeclock-allocation-error",
            "Could not update task hours. Try again.",
        )
    }
}
