//! Identity, break-resume and fixture edge tests for #4531.

use chrono::{TimeZone, Utc};
use uuid::Uuid;

use crate::allocation::{AllocationStatus, TimeclockAllocation};
use crate::allocation_reconcile::{
    next_allocation_revision, reconcile_task_allocations, AllocationReconcileInput,
    AllocationReconciliation, ReconciledAllocation,
};
use crate::employee_identity::{
    authorize_allocation, resolve_employee_access, AllocationUnavailable, EmployeeIdentityLink,
    EmployeeRelation, TaskScope,
};
use crate::reconcile_fixture::{
    reconcile_fixture_id, reference_day, ReconcileDayFixture, ReconcileScope,
};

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

fn reconcile(scope: &ReconcileScope, fixture: &ReconcileDayFixture) -> AllocationReconciliation {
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

#[test]
fn identity_requires_verified_branch_link_and_never_grants_delegate_task_credit() {
    let scope = scope();
    let link = scope.identity_link();
    let task = TaskScope {
        task_id: scope.task_a,
        branch_id: scope.branch_id,
    };

    let verified = resolve_employee_access(
        scope.branch_id,
        Some(scope.user_id),
        scope.employee_id,
        true,
        &[link.clone()],
    );
    assert!(verified.attendance_allowed);
    assert_eq!(
        authorize_allocation(&verified, Some(task)),
        Ok(crate::employee_identity::VerifiedAllocationScope {
            branch_id: scope.branch_id,
            employee_id: scope.employee_id,
            user_id: scope.user_id,
            task_id: scope.task_a,
        })
    );

    let unlinked = resolve_employee_access(
        scope.branch_id,
        Some(scope.user_id),
        scope.employee_id,
        true,
        &[],
    );
    assert!(unlinked.attendance_allowed, "missing link keeps attendance usable");
    assert_eq!(unlinked.allocation, Err(AllocationUnavailable::Unlinked));
    assert_eq!(authorize_allocation(&unlinked, Some(task)), Err(AllocationUnavailable::Unlinked));

    let delegated_link = EmployeeIdentityLink {
        id: Uuid::new_v4(),
        relation: EmployeeRelation::DelegatedPunch,
        ..link.clone()
    };
    let delegated = resolve_employee_access(
        scope.branch_id,
        Some(scope.user_id),
        scope.employee_id,
        true,
        &[delegated_link],
    );
    assert!(delegated.attendance_allowed, "delegated punch remains available");
    assert_eq!(
        delegated.allocation,
        Err(AllocationUnavailable::DelegatedWithoutTaskCredit)
    );

    let ambiguous_link = EmployeeIdentityLink {
        id: Uuid::new_v4(),
        relation: EmployeeRelation::Manager,
        ..link.clone()
    };
    let ambiguous = resolve_employee_access(
        scope.branch_id,
        Some(scope.user_id),
        scope.employee_id,
        true,
        &[link.clone(), ambiguous_link],
    );
    assert!(ambiguous.attendance_allowed, "ambiguous link keeps attendance usable");
    assert_eq!(ambiguous.allocation, Err(AllocationUnavailable::Ambiguous));

    let cross_branch = resolve_employee_access(
        scope.branch_id,
        Some(scope.user_id),
        scope.employee_id,
        false,
        &[link.clone()],
    );
    assert!(!cross_branch.attendance_allowed);
    assert_eq!(cross_branch.allocation, Err(AllocationUnavailable::CrossBranch));

    let other_branch_link = EmployeeIdentityLink {
        branch_id: Uuid::new_v4(),
        ..link.clone()
    };
    let other_branch = resolve_employee_access(
        scope.branch_id,
        Some(scope.user_id),
        scope.employee_id,
        true,
        &[other_branch_link],
    );
    assert_eq!(other_branch.allocation, Err(AllocationUnavailable::Unlinked));

    let cross_task = TaskScope {
        task_id: scope.task_b,
        branch_id: Uuid::new_v4(),
    };
    assert_eq!(
        authorize_allocation(&verified, Some(cross_task)),
        Err(AllocationUnavailable::TaskOutOfBranch)
    );
    assert_eq!(
        authorize_allocation(&verified, None),
        Err(AllocationUnavailable::TaskUnavailable)
    );
    assert_eq!(
        resolve_employee_access(
            Uuid::nil(),
            Some(scope.user_id),
            scope.employee_id,
            true,
            &[link.clone()]
        )
        .allocation,
        Err(AllocationUnavailable::MissingBranch)
    );
    assert_eq!(
        resolve_employee_access(scope.branch_id, None, scope.employee_id, true, &[link])
            .allocation,
        Err(AllocationUnavailable::MissingAuthentication)
    );
}

#[test]
fn break_clears_active_task_and_time_stays_unallocated_without_resume() {
    let scope = scope();
    let mut fixture = day_fixture(reference_day(&scope));
    fixture
        .attributions
        .retain(|event| event.source_event_id != scope.task_event_id("ref-resume-a"));
    let result = reconcile(&scope, &fixture);

    assert_eq!(result.worked_minutes, 420);
    assert_eq!(result.break_minutes, 60);
    match (
        allocation_for(&result, scope.task_a),
        allocation_for(&result, scope.task_b),
    ) {
        (Some(a), Some(b)) => {
            assert_eq!(a.minutes, 110, "task A ends at the 12:00 break");
            assert_eq!(b.minutes, 60);
        }
        _ => assert!(false, "tasks before the break keep their allocations"),
    }
    assert_eq!(
        result.unallocated_minutes, 250,
        "10m before pick + 240m after break without resume"
    );
    assert!(result
        .allocations
        .iter()
        .all(|item| item.status == AllocationStatus::Confirmed));
}

#[test]
fn reconcile_fixture_ids_are_deterministic_and_branch_scoped() {
    let scope = scope();
    let other_branch = Uuid::from_u128(0x7000_0000_0000_0000_0000_0000_0000_0002);
    let other = ReconcileScope::new(
        other_branch,
        scope.user_id,
        scope.employee_id,
        scope.task_a,
        scope.task_b,
    );
    let first = day_fixture(reference_day(&scope));
    let again = day_fixture(reference_day(&scope));
    let elsewhere = day_fixture(reference_day(&other));
    assert_eq!(first.punches, again.punches, "fixture ids and times are stable");
    assert_eq!(first.attributions, again.attributions);
    assert_ne!(
        first.punches[0].source_event_id,
        elsewhere.punches[0].source_event_id,
        "branch changes the fixture ids"
    );
    assert_eq!(scope.identity_link(), scope.identity_link());
    assert!(first
        .punches
        .iter()
        .all(|punch| !punch.source_event_id.is_nil()));
}

#[test]
fn allocation_revision_advances_only_for_matching_task_workday() {
    let scope = scope();
    let fixture = day_fixture(reference_day(&scope));
    let existing = vec![TimeclockAllocation {
        id: Uuid::new_v4(),
        branch_id: scope.branch_id,
        source_task_id: scope.task_a,
        employee_id: scope.employee_id,
        workday: fixture.workday,
        minutes: 60,
        revision: 4,
        status: AllocationStatus::Confirmed,
        updated_at: fixture.now,
    }];
    assert_eq!(
        next_allocation_revision(
            &existing,
            scope.branch_id,
            scope.employee_id,
            fixture.workday,
            scope.task_a
        ),
        5
    );
    assert_eq!(
        next_allocation_revision(
            &existing,
            scope.branch_id,
            scope.employee_id,
            fixture.workday,
            scope.task_b
        ),
        1
    );
    assert_eq!(
        next_allocation_revision(
            &existing,
            Uuid::new_v4(),
            scope.employee_id,
            fixture.workday,
            scope.task_a
        ),
        1
    );
}

#[test]
fn explicit_selection_cannot_override_competing_self_links() {
    let scope = scope();
    let own = scope.identity_link();
    let mut other = EmployeeIdentityLink {
        id: scope.punch_id("second-link"),
        employee_id: scope.punch_id("second-worker"),
        ..own.clone()
    };
    let resolve = |other| {
        resolve_employee_access(
            scope.branch_id,
            Some(scope.user_id),
            scope.employee_id,
            true,
            &[own.clone(), other],
        )
    };
    let ambiguous = resolve(other.clone());
    assert!(ambiguous.attendance_allowed);
    assert_eq!(ambiguous.allocation, Err(AllocationUnavailable::Ambiguous));
    other.relation = EmployeeRelation::DelegatedPunch;
    assert!(resolve(other).allocation.is_ok());
}

#[test]
fn switch_is_visible_at_acceptance_without_earning_time_early() {
    let scope = scope();
    let mut day = day_fixture(reference_day(&scope));
    day.punches.truncate(1);
    day.attributions.truncate(2);
    day.now = day.attributions[1].at;
    let result = reconcile(&scope, &day);
    assert_eq!(result.segments.len(), 2);
    let previous = &result.segments[0];
    let active = &result.segments[1];
    assert_eq!(previous.end, Some(active.start));
    assert_eq!(active.start, day.now);
    assert!(active.open);
    assert_eq!(active.task_id, scope.task_b);
    assert_eq!(active.exact_seconds, 0);
    assert_eq!(result.unallocated_minutes, 10);
}

#[test]
fn aggregate_fractional_intervals_before_converting_to_seconds() {
    let scope = scope();
    let mut day = day_fixture(crate::reconcile_fixture::short_segments_across_transition(&scope));
    let start = day.punches[0].at;
    day.punches[1].at = start + chrono::Duration::milliseconds(29_750);
    day.punches[3].at = day.punches[2].at + chrono::Duration::milliseconds(30_250);
    let result = reconcile(&scope, &day);
    assert_eq!(result.work.total_work_seconds, 60);
    assert_eq!(result.worked_minutes, 1);
    assert_eq!(result.allocations[0].minutes, 1);
    assert_eq!(result.unallocated_seconds, 0);
}

#[test]
fn duplicate_in_and_foreign_replay_do_not_inflate_or_suppress_work() {
    let scope = scope();
    let mut day = day_fixture(reference_day(&scope));
    let mut foreign = day.punches[0].clone();
    foreign.branch_id = scope.punch_id("other-branch");
    let mut repeated = day.punches[0].clone();
    repeated.source_event_id = scope.punch_id("duplicate-in");
    repeated.at += chrono::Duration::minutes(20);
    day.punches.insert(0, foreign);
    day.punches.push(repeated);
    let result = reconcile(&scope, &day);
    assert!(!result.open);
    assert_eq!(result.worked_minutes, 420);
    assert_eq!(result.unallocated_minutes, 25);
    assert_eq!(result.work.working.len(), 2);
}

#[test]
fn corrected_break_invalidates_a_pick_without_auto_resuming() {
    let scope = scope();
    let mut day = day_fixture(reference_day(&scope));
    day.punches[2].at += chrono::Duration::minutes(30);
    let result = reconcile(&scope, &day);
    assert_eq!(result.worked_minutes, 390);
    assert_eq!(result.break_minutes, 90);
    assert_eq!(result.unallocated_minutes, 220);
    assert_eq!(allocation_for(&result, scope.task_a).map(|a| a.minutes), Some(110));
    assert_eq!(day.attributions.len(), 3);
}

#[test]
fn spring_forward_measures_elapsed_time_across_offset_change() -> Result<(), chrono::ParseError> {
    let scope = scope();
    let mut day = day_fixture(crate::reconcile_fixture::short_segments_across_transition(&scope));
    let start = chrono::DateTime::parse_from_rfc3339("2026-03-29T01:59:30+01:00")?;
    let end = chrono::DateTime::parse_from_rfc3339("2026-03-29T03:00:35+02:00")?;
    day.punches[0].at = start.with_timezone(&Utc);
    day.punches[1].at = day.punches[0].at + chrono::Duration::seconds(25);
    day.punches[2].at = day.punches[1].at + chrono::Duration::seconds(5);
    day.punches[3].at = end.with_timezone(&Utc);
    day.attributions[0].at = day.punches[0].at;
    day.attributions[1].at = day.punches[2].at;
    let result = reconcile(&scope, &day);
    assert_eq!(result.work.total_work_seconds, 60);
    assert_eq!(result.break_seconds, 5);
    assert_eq!(result.allocations[0].minutes, 1);
    Ok(())
}
