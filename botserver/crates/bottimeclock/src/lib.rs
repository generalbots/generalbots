pub mod allocation;
pub mod allocation_handlers;
mod allocation_reconcile_types;
pub mod allocation_reconcile;
mod allocation_sync;
pub mod allocation_store;
mod attribution_store;
pub mod db;
pub mod employee_identity;
pub mod fixture;
pub mod handlers;
pub mod intent;
pub mod reconcile;
pub mod reconcile_fixture;
pub mod reports;
pub mod routes;
pub mod storage;
mod workday_access;
mod worker_lock;
pub mod workday_handlers;
mod workday_queries;
pub mod workday_reconcile;
pub mod workday_service;
pub mod workday_view;

pub use allocation::{
    AllocationStatus, AllocationUpsertRequest, TimeclockAllocation,
};
pub use allocation_reconcile::{
    reconcile_task_allocations, reconcile_with_downstream, AllocationOutcome,
    AllocationReconcileInput, AllocationReconciliation, AllocationSegment, PendingReason,
    PendingReconciliation, ReconciledAllocation, TaskAttributionEvent,
};
pub use employee_identity::{
    authorize_allocation, resolve_employee_access, AllocationUnavailable, EmployeeAccess,
    EmployeeIdentityLink, EmployeeRelation, VerifiedAllocationScope, VerifiedEmployeeIdentity,
};
pub use fixture::{
    ensure_fixture_schema_on, seed_timeclock_fixture, FixtureScope, FixtureSummary,
};
pub use intent::{ClockDirection, TimeClockRequest, TimeClockRequestKind};
pub use reconcile::{
    events_for_day, timeline_for_day, workday_date_for, workday_intervals_for_day, StoredEvent,
};
pub use routes::configure;
pub use workday_reconcile::{
    reconcile_workday, workday_date_for_punches, AcceptedInterval, AcceptedIntervalKind,
    SourcePunch, WorkdayReconciliation,
};

#[cfg(test)]
mod reconcile_edge_tests;
#[cfg(test)]
mod reconcile_tests;
