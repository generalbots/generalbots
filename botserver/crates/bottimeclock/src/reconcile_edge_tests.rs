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
