//! #4290 — deterministic roster allocation. Proposals only: no personnel
//! record, notification or persisted assignment is changed by this module.

mod capacity;
mod engine;

use chrono::NaiveDate;
use uuid::Uuid;

use super::calendar::WorkCalendar;
use super::types::*;

pub use capacity::{
    add_assignment_workload, expand_interval_days, member_base_capacity, member_qualifies,
};

/// Allocate runnable planning work across a roster snapshot. When `previous`
/// is supplied with explicit exclusions, pins or `rerun_task_ids`, unaffected
/// proposals (and their unfilled records) are preserved and only affected
/// work is recalculated. A missing or stale roster produces role demand and
/// vacancies, never invented people or qualifications.
pub fn allocate_roster(
    tasks: &[PlanningTask],
    entries: &[TaskScheduleEntry],
    calendar: &WorkCalendar,
    roster: Option<&RosterSnapshot>,
    previous: Option<&AllocationPlan>,
    excluded: &[Uuid],
    pinned: &[ProposedAssignment],
    rerun_task_ids: &[Uuid],
    revision: u32,
) -> AllocationPlan {
    engine::allocate_roster_impl(
        tasks,
        entries,
        calendar,
        roster,
        previous,
        excluded,
        pinned,
        rerun_task_ids,
        revision,
        None,
    )
}

/// Same allocation with the program headcount ceiling applied as a limit on
/// unique people proposed, never as full-time-equivalent hours.
pub fn allocate_roster_with_ceiling(
    tasks: &[PlanningTask],
    entries: &[TaskScheduleEntry],
    calendar: &WorkCalendar,
    roster: Option<&RosterSnapshot>,
    previous: Option<&AllocationPlan>,
    excluded: &[Uuid],
    pinned: &[ProposedAssignment],
    rerun_task_ids: &[Uuid],
    revision: u32,
    headcount_ceiling: Option<u32>,
) -> AllocationPlan {
    engine::allocate_roster_impl(
        tasks,
        entries,
        calendar,
        roster,
        previous,
        excluded,
        pinned,
        rerun_task_ids,
        revision,
        headcount_ceiling,
    )
}

/// Used by the scheduler for resource-constrained finish and overload totals.
pub fn resource_profile_finish(
    tasks: &[PlanningTask],
    entries: &[TaskScheduleEntry],
    roster: Option<&RosterSnapshot>,
    calendar: &WorkCalendar,
    allocations: Option<&AllocationPlan>,
) -> (Option<NaiveDate>, f32) {
    engine::resource_profile_finish_impl(tasks, entries, roster, calendar, allocations)
}
