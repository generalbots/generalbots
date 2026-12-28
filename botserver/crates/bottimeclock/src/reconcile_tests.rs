//! Offline acceptance tests for #4531 reconciliation.

use botclock::punch::PunchKind;
use chrono::{DateTime, Duration, TimeZone, Utc};
use uuid::Uuid;

use crate::allocation::{AllocationStatus, TimeclockAllocation};
use crate::allocation_reconcile::{
    next_allocation_revision, reconcile_task_allocations, reconcile_with_downstream,
    recover_pending, AllocationReconcileInput, AllocationReconciliation, ReconciledAllocation,
    TaskAttributionEvent,
};
use crate::employee_identity::{
    authorize_allocation, resolve_employee_access, AllocationUnavailable, EmployeeIdentityLink,
    EmployeeRelation, TaskScope,
};
use crate::reconcile_fixture::{
    epic_reference_day, open_shift_day, overnight_day, reconcile_fixture_id, reference_day,
    short_segments_across_transition, zero_allocation_day, ReconcileDayFixture, ReconcileScope,
};
use crate::workday_reconcile::{reconcile_workday, workday_date_for_punches};

#[path = "projection_tests.rs"]
mod projection_tests;

fn scope() -> ReconcileScope {
    let branch = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0001);
    ReconcileScope::new(
        branch,
        Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0011),
        Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0021),
        reconcile_fixture_id(branch, "task-a"),
        reconcile_fixture_id(branch, "task-b"),
    )
}

fn day_fixture(fixture: Option<ReconcileDayFixture>) -> ReconcileDayFixture {
    match fixture {
        Some(value) => value,
        None => {
            assert!(false, "fixture builds for the fixed dates");
            ReconcileDayFixture {
                workday: chrono::NaiveDate::MIN,
                now: Utc.timestamp_opt(0, 0).single().unwrap_or_else(Utc::now),
                punches: Vec::new(),
                attributions: Vec::new(),
            }
        }
    }
}

fn reconcile(
    scope: &ReconcileScope,
    fixture: &ReconcileDayFixture,
) -> AllocationReconciliation {
    let input = AllocationReconcileInput {
        branch_id: scope.branch_id,
        employee_id: scope.employee_id,
        workday: fixture.workday,
        now: fixture.now,
        revision: 1,
        punches: &fixture.punches,
        attributions: &fixture.attributions,
    };
    reconcile_task_allocations(&input)
}

fn allocation_for<'a>(
    result: &'a AllocationReconciliation,
    task_id: Uuid,
) -> Option<&'a ReconciledAllocation> {
    result
        .allocations
        .iter()
        .find(|allocation| allocation.task_id == task_id)
}

fn assert_no_overlap(result: &AllocationReconciliation) {
    let mut previous_end: Option<DateTime<Utc>> = None;
    for segment in &result.segments {
        if let Some(previous) = previous_end {
            assert!(segment.start >= previous, "segments never overlap");
        }
        previous_end = Some(segment.effective_end(result.reconciled_at));
    }
}

#[test]
fn reference_day_reconciles_switches_breaks_and_unallocated_time() {
    let scope = scope();
    let fixture = day_fixture(reference_day(&scope));
    let result = reconcile(&scope, &fixture);

    assert_eq!(result.work.worked_minutes, 420, "7 worked hours");
    assert_eq!(result.worked_minutes, 420);
    assert_eq!(result.break_minutes, 60, "one unpaid hour");
    assert_eq!(result.work.working.len(), 2, "two worked intervals");
    assert_eq!(result.work.breaks.len(), 1, "one break interval");
    assert_eq!(result.work.total_work_seconds, 420 * 60);
    assert_eq!(result.work.total_break_seconds, 60 * 60);
    assert_eq!(result.work.working[0].end, Some(result.work.breaks[0].start));
    assert_eq!(result.work.breaks[0].end, Some(result.work.working[1].start));
    assert_eq!(
        result.work.working[0].workday, fixture.workday,
        "all intervals carry the workday date"
    );
    assert_eq!(result.work.working[0].kind, crate::workday_reconcile::AcceptedIntervalKind::Work);
    assert_eq!(result.work.breaks[0].kind, crate::workday_reconcile::AcceptedIntervalKind::Break);
    assert!(!result.open && !result.is_provisional());

    let task_a = allocation_for(&result, scope.task_a);
    let task_b = allocation_for(&result, scope.task_b);
    match (task_a, task_b) {
        (Some(a), Some(b)) => {
            assert_eq!(a.exact_seconds, 335 * 60, "10m + 60m + 225m");
            assert_eq!(a.minutes, 335);
            assert_eq!(a.status, AllocationStatus::Confirmed);
            assert_eq!(b.exact_seconds, 60 * 60);
            assert_eq!(b.minutes, 60);
            assert_eq!(b.status, AllocationStatus::Confirmed);
        }
        _ => assert!(false, "both tasks received a confirmed allocation"),
    }
    assert_eq!(result.allocations.len(), 2);
    assert_eq!(result.unallocated_seconds, 25 * 60, "10m before pick + 15m after break");
    assert_eq!(result.unallocated_minutes, 25);
    let allocated: i64 = result.allocations.iter().map(|item| item.exact_seconds).sum();
    assert_eq!(allocated + result.unallocated_seconds, result.work.total_work_seconds);
    assert_no_overlap(&result);
}

#[test]
fn epic_reference_day_reconciles_switches_and_break() {
    let scope = scope();
    let fixture = day_fixture(epic_reference_day(&scope, false));
    let result = reconcile(&scope, &fixture);
    assert_eq!(result.worked_minutes, 480);
    assert_eq!(result.break_minutes, 60);
    assert_eq!(result.unallocated_minutes, 0);
    assert_eq!(allocation_for(&result, scope.task_a).map(|a| a.minutes), Some(420));
    assert_eq!(allocation_for(&result, scope.task_b).map(|a| a.minutes), Some(60));
    let replay = reconcile(&scope, &fixture);
    assert_eq!(replay.allocations, result.allocations, "replay is stable");
    assert_eq!(replay.unallocated_minutes, 0);
}

#[test]
fn epic_reference_day_unassigned_tail_leaves_thirty_minutes() {
    let scope = scope();
    let fixture = day_fixture(epic_reference_day(&scope, true));
    let result = reconcile(&scope, &fixture);
    assert_eq!(result.worked_minutes, 480);
    assert_eq!(result.break_minutes, 60);
    assert_eq!(result.unallocated_minutes, 30);
    let assigned: u32 = result.allocations.iter().map(|a| a.minutes).sum();
    assert_eq!(assigned, 450);
    assert_eq!(allocation_for(&result, scope.task_a).map(|a| a.minutes), Some(390));
    assert_eq!(allocation_for(&result, scope.task_b).map(|a| a.minutes), Some(60));
}

#[test]
fn zero_allocation_day_keeps_all_worked_time_unallocated() {
    let scope = scope();
    let fixture = day_fixture(zero_allocation_day(&scope));
    let result = reconcile(&scope, &fixture);
    assert!(result.allocations.is_empty(), "no task choice means no allocation");
    assert_eq!(result.worked_minutes, 420);
    assert_eq!(result.unallocated_seconds, 420 * 60);
    assert_eq!(result.unallocated_minutes, 420);
    assert_eq!(result.break_minutes, 60, "break still never contributes");
}

#[test]
fn open_shift_shows_provisional_allocation_only() {
    let scope = scope();
    let fixture = day_fixture(open_shift_day(&scope));
    let result = reconcile(&scope, &fixture);

    assert!(result.open);
    assert!(result.is_provisional());
    assert_eq!(result.worked_minutes, 150, "09:00-11:30 open interval");
    assert_eq!(result.unallocated_minutes, 30);
    match allocation_for(&result, scope.task_a) {
        Some(allocation) => {
            assert_eq!(allocation.minutes, 120, "09:30-11:30 provisional");
            assert_eq!(allocation.status, AllocationStatus::OpenShift);
            assert!(allocation.provisional);
        }
        None => assert!(false, "provisional task allocation exists"),
    }
    match result.work.working.first() {
        Some(interval) => {
            assert!(interval.open);
            assert!(interval.end.is_none());
            assert_eq!(
                interval.exact_seconds(result.reconciled_at) / 60,
                150,
                "open interval accrues to reconciliation time"
            );
        }
        None => assert!(false, "open working interval exists"),
    }
}

#[test]
fn overnight_shift_with_break_is_one_450_minute_workday() {
    let scope = scope();
    let fixture = day_fixture(overnight_day(&scope));
    let result = reconcile(&scope, &fixture);

    assert_eq!(result.work.workday, fixture.workday);
    assert_eq!(result.worked_minutes, 450, "480 gross minus 30 break");
    assert_eq!(result.break_minutes, 30);
    assert_eq!(result.work.working.len(), 2);
    assert!(result
        .work
        .working
        .iter()
        .all(|interval| interval.workday == fixture.workday));
    assert!(result
        .work
        .breaks
        .iter()
        .all(|interval| interval.workday == fixture.workday));
    assert_eq!(result.work.working[0].exact_seconds(result.reconciled_at), 120 * 60);
    assert_eq!(result.work.working[1].exact_seconds(result.reconciled_at), 330 * 60);
    match allocation_for(&result, scope.task_a) {
        Some(allocation) => {
            assert_eq!(allocation.exact_seconds, 450 * 60);
            assert_eq!(allocation.minutes, 450);
            assert_eq!(allocation.status, AllocationStatus::Confirmed);
        }
        None => assert!(false, "overnight allocation exists"),
    }
    assert_eq!(result.unallocated_minutes, 0);
    assert!(!result.open, "closed at 06:00");
    assert_no_overlap(&result);

    let after_midnight = (fixture.workday + Duration::days(1))
        .and_hms_opt(2, 0, 0)
        .map(|naive| naive.and_utc())
        .unwrap_or(fixture.now);
    let date_for_shift = workday_date_for_punches(
        &fixture.punches,
        scope.branch_id,
        scope.employee_id,
        after_midnight,
    );
    assert_eq!(date_for_shift, fixture.workday, "overnight shift stays on its start day");
}

#[test]
fn timezone_transition_and_short_segments_convert_minutes_once() {
    let scope = scope();
    let fixture = day_fixture(short_segments_across_transition(&scope));
    let result = reconcile(&scope, &fixture);

    assert_eq!(result.work.workday.to_string(), "2026-03-29", "DST transition date");
    assert_eq!(result.work.working.len(), 2);
    let first_seconds = result.work.working[0].exact_seconds(result.reconciled_at);
    let second_seconds = result.work.working[1].exact_seconds(result.reconciled_at);
    assert_eq!(first_seconds, 50);
    assert_eq!(second_seconds, 45);
    assert_eq!(result.work.total_work_seconds, 95);
    assert_eq!(result.worked_minutes, 1, "95s totals one whole minute once");
    assert_eq!(result.unallocated_minutes, 0);
    match allocation_for(&result, scope.task_a) {
        Some(allocation) => {
            assert_eq!(allocation.exact_seconds, 95);
            assert_eq!(allocation.minutes, 1);
        }
        None => assert!(false, "short segment allocation exists"),
    }
}

#[test]
fn retried_punch_and_switch_replay_the_original_outcome() {
    let scope = scope();
    let fixture = day_fixture(reference_day(&scope));
    let original = reconcile(&scope, &fixture);

    let mut replayed = fixture.clone();
    replayed.punches.extend(fixture.punches.iter().cloned());
    replayed.attributions.extend(fixture.attributions.iter().cloned());
    // A conflicting replay of the same switch id must still keep the original.
    if let Some(first_switch) = fixture.attributions.get(1) {
        let mut conflicting = first_switch.clone();
        conflicting.task_id = Some(scope.task_a);
        conflicting.at = fixture
            .workday
            .and_hms_opt(11, 30, 0)
            .map(|naive| naive.and_utc())
            .unwrap_or(conflicting.at);
        replayed.attributions.push(conflicting);
    }

    assert_eq!(reconcile(&scope, &replayed), original);
}

#[test]
fn racing_switches_leave_at_most_one_open_allocation_and_count_once() {
    let scope = scope();
    let workday = chrono::NaiveDate::from_ymd_opt(2026, 12, 19).unwrap_or(chrono::NaiveDate::MIN);
    let start = workday
        .and_hms_opt(9, 0, 0)
        .map(|naive| naive.and_utc())
        .unwrap_or_else(Utc::now);
    let switch_at = workday
        .and_hms_opt(12, 0, 0)
        .map(|naive| naive.and_utc())
        .unwrap_or_else(Utc::now);
    let now = workday
        .and_hms_opt(13, 0, 0)
        .map(|naive| naive.and_utc())
        .unwrap_or_else(Utc::now);
    let punches = vec![crate::workday_reconcile::SourcePunch::new(
        scope.branch_id,
        scope.employee_id,
        scope.punch_id("race-in"),
        PunchKind::In,
        start,
    )];
    let switch_to_b = TaskAttributionEvent::assign(
        scope.branch_id,
        scope.employee_id,
        workday,
        reconcile_fixture_id(scope.branch_id, "race-switch-b"),
        scope.task_b,
        switch_at,
    );
    let switch_to_a = TaskAttributionEvent::assign(
        scope.branch_id,
        scope.employee_id,
        workday,
        reconcile_fixture_id(scope.branch_id, "race-switch-a"),
        scope.task_a,
        switch_at,
    );
    let assign_a = TaskAttributionEvent::assign(
        scope.branch_id,
        scope.employee_id,
        workday,
        reconcile_fixture_id(scope.branch_id, "race-assign-a"),
        scope.task_a,
        start,
    );

    let forward = vec![assign_a.clone(), switch_to_b.clone(), switch_to_a.clone()];
    let reversed = vec![assign_a, switch_to_a, switch_to_b];
    let make = |attributions: &[TaskAttributionEvent]| {
        let input = AllocationReconcileInput {
            branch_id: scope.branch_id,
            employee_id: scope.employee_id,
            workday,
            now,
            revision: 1,
            punches: &punches,
            attributions,
        };
        reconcile_task_allocations(&input)
    };
    let first = make(&forward);
    let second = make(&reversed);

    assert_eq!(first.allocations, second.allocations, "equal timestamps serialize deterministically");
    assert_eq!(first.segments, second.segments);
    assert!(first.open);
    assert_eq!(
        first.segments.iter().filter(|segment| segment.open).count(),
        1,
        "at most one allocation segment is open"
    );
    assert_eq!(first.worked_minutes, 240);
    let allocated: i64 = first.allocations.iter().map(|item| item.exact_seconds).sum();
    assert!(allocated <= first.work.total_work_seconds, "never counts an instant twice");
    assert_no_overlap(&first);
}

#[test]
fn downstream_failure_retains_punches_and_recovers_pending_from_source_id() {
    let scope = scope();
    let fixture = day_fixture(reference_day(&scope));
    let input = AllocationReconcileInput {
        branch_id: scope.branch_id,
        employee_id: scope.employee_id,
        workday: fixture.workday,
        now: fixture.now,
        revision: 3,
        punches: &fixture.punches,
        attributions: &fixture.attributions,
    };
    let failed = reconcile_with_downstream(&input, false);
    assert!(!failed.applied);
    assert!(!failed.pending.is_empty());
    assert_eq!(failed.reconciliation.worked_minutes, 420, "accepted attendance is retained");
    assert_eq!(failed.reconciliation.revision, 3);

    let switch_source = scope.task_event_id("ref-switch-b");
    match recover_pending(&failed.pending, switch_source) {
        Some(pending) => {
            assert_eq!(pending.task_id, scope.task_b);
            assert_eq!(pending.workday, fixture.workday);
            assert_eq!(pending.employee_id, scope.employee_id);
            assert_eq!(pending.exact_seconds, 60 * 60);
        }
        None => assert!(false, "pending reconciliation is recoverable by source id"),
    }
    assert!(recover_pending(&failed.pending, Uuid::new_v4()).is_none());

    let retried = reconcile_with_downstream(&input, true);
    assert!(retried.applied);
    assert!(retried.pending.is_empty());
    assert_eq!(retried.reconciliation, failed.reconciliation, "replay is stable");
}
