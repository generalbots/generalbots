//! Public data types for Timeclock task-allocation reconciliation (#4531).

use chrono::{DateTime, NaiveDate, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::allocation::AllocationStatus;
use crate::workday_reconcile::WorkdayReconciliation;

/// Accepted task pick/switch/resume/clear event with a stable source id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct TaskAttributionEvent {
    pub branch_id: Uuid,
    pub employee_id: Uuid,
    pub workday: NaiveDate,
    pub source_event_id: Uuid,
    /// `Some(task)` picks, switches or resumes a task; `None` clears it.
    pub task_id: Option<Uuid>,
    pub at: DateTime<Utc>,
}

impl TaskAttributionEvent {
    pub fn assign(
        branch_id: Uuid,
        employee_id: Uuid,
        workday: NaiveDate,
        source_event_id: Uuid,
        task_id: Uuid,
        at: DateTime<Utc>,
    ) -> Self {
        Self {
            branch_id,
            employee_id,
            workday,
            source_event_id,
            task_id: Some(task_id),
            at,
        }
    }

    pub fn clear(
        branch_id: Uuid,
        employee_id: Uuid,
        workday: NaiveDate,
        source_event_id: Uuid,
        at: DateTime<Utc>,
    ) -> Self {
        Self {
            branch_id,
            employee_id,
            workday,
            source_event_id,
            task_id: None,
            at,
        }
    }
}

/// Input for reconciling one employee's workday allocations.
#[derive(Debug, Clone)]
pub struct AllocationReconcileInput<'a> {
    pub branch_id: Uuid,
    pub employee_id: Uuid,
    pub workday: NaiveDate,
    pub now: DateTime<Utc>,
    pub revision: u64,
    pub punches: &'a [crate::workday_reconcile::SourcePunch],
    pub attributions: &'a [TaskAttributionEvent],
}

/// One auditable half-open allocation segment bounded by worked time.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AllocationSegment {
    pub task_id: Uuid,
    pub workday: NaiveDate,
    pub start: DateTime<Utc>,
    pub end: Option<DateTime<Utc>>,
    pub open: bool,
    pub start_event_id: Uuid,
    pub end_event_id: Option<Uuid>,
    pub work_start_event_id: Uuid,
    pub work_end_event_id: Option<Uuid>,
    pub exact_seconds: i64,
}

impl AllocationSegment {
    pub fn effective_end(&self, now: DateTime<Utc>) -> DateTime<Utc> {
        match self.end {
            Some(end) => end,
            None => {
                if now > self.start {
                    now
                } else {
                    self.start
                }
            }
        }
    }

    pub fn exact_seconds_at(&self, now: DateTime<Utc>) -> i64 {
        (self.effective_end(now) - self.start).num_seconds().max(0)
    }
}

/// One task's aggregated allocation for the workday. Exact seconds are summed
/// first and converted to whole minutes once.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReconciledAllocation {
    pub task_id: Uuid,
    pub employee_id: Uuid,
    pub workday: NaiveDate,
    pub exact_seconds: i64,
    pub minutes: u32,
    pub status: AllocationStatus,
    pub revision: u64,
    pub provisional: bool,
    pub source_event_ids: Vec<Uuid>,
}

/// Why a downstream allocation write is still pending.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PendingReason {
    DownstreamUnavailable,
}

impl PendingReason {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::DownstreamUnavailable => "downstream_unavailable",
        }
    }
}

/// Reconciliation work that was accepted at the punch boundary but not yet
/// written downstream. It can be recovered by its source event id.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PendingReconciliation {
    pub source_event_id: Uuid,
    pub task_id: Uuid,
    pub employee_id: Uuid,
    pub workday: NaiveDate,
    pub revision: u64,
    pub exact_seconds: i64,
    pub reason: PendingReason,
}

/// Complete reconciliation result for one employee/workday.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AllocationReconciliation {
    pub branch_id: Uuid,
    pub employee_id: Uuid,
    pub workday: NaiveDate,
    pub reconciled_at: DateTime<Utc>,
    pub revision: u64,
    pub work: WorkdayReconciliation,
    pub segments: Vec<AllocationSegment>,
    pub allocations: Vec<ReconciledAllocation>,
    pub unallocated_seconds: i64,
    pub unallocated_minutes: u32,
    pub break_seconds: i64,
    pub break_minutes: i64,
    pub worked_minutes: i64,
    pub open: bool,
}

impl AllocationReconciliation {
    /// True when any allocation is provisional because the shift is open.
    pub fn is_provisional(&self) -> bool {
        self.open
    }
}

/// Result of attempting to publish the reconciliation downstream.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AllocationOutcome {
    pub reconciliation: AllocationReconciliation,
    pub pending: Vec<PendingReconciliation>,
    pub applied: bool,
}
