//! #4533 — validation refusals, link history and reconciliation conflicts.

use super::durability_test_support::*;
use super::test_store::TestSnapshotStore;
use super::*;
use bottimeclock::allocation::{minutes_to_hours, AllocationStatus, TimeclockAllocation};
use crate::timeclock_types::ApplyTimeclockActualsRequest;
use chrono::NaiveDate;

fn allocation(
    id: u128,
    source_task_id: u128,
    workday: NaiveDate,
    minutes: u32,
    revision: u64,
) -> TimeclockAllocation {
    TimeclockAllocation {
        id: Uuid::from_u128(id),
        branch_id: Uuid::from_u128(77),
        source_task_id: Uuid::from_u128(source_task_id),
        employee_id: Uuid::from_u128(501),
        workday,
        minutes,
        revision,
        status: AllocationStatus::Confirmed,
        updated_at: Utc::now(),
    }
}

fn apply_request(base_revision: Option<u64>) -> ApplyTimeclockActualsRequest {
    ApplyTimeclockActualsRequest {
        workday: None,
        status_date: None,
        base_revision,
    }
}

#[tokio::test]
async fn validation_refusals_and_link_history_keep_project_unchanged() {
    let store = Arc::new(TestSnapshotStore::new());
    let service = ProjectService::with_test_store(store);
    let (mut project, mut tasks, resources, assignments) = two_task_plan();
    project.status_date = Some(date(10));
    tasks[0].actual_start = None;
    let task_a = tasks[0].id;
    let task_b = tasks[1].id;
    let project_id = project.id;
    let stored = ok(
        service
            .import_data_durable(import_result(project, tasks.clone(), resources, assignments))
            .await,
    );
    assert_eq!(stored.project.revision, 1);
    let (_, _, _) = service
        .confirm_timeclock_link_durable(
            project_id,
            Uuid::from_u128(1001),
            task_a,
            Uuid::from_u128(11),
            "reviewer",
            Some(1),
        )
        .await
        .expect("link confirmed");
    let allocations = vec![allocation(1, 1001, date(5), 420, 1)];

    let missing_start = service
        .apply_timeclock_actuals_durable(
            project_id,
            &apply_request(Some(2)),
            &allocations,
            None,
        )
        .await
        .expect("evaluation outcome");
    match missing_start {
        TimeclockApplyOutcome::Issues { project, issues } => {
            assert_eq!(project.revision, 2);
            assert!(issues.iter().any(|issue| issue.field == "actual_start"));
        }
        other => panic!("expected validation issues, got {other:?}"),
    }

    let mut with_start = service.get_task(task_a).await.expect("task A");
    with_start.actual_start = Some(date(1));
    ok(service.update_task_durable(with_start, Some(2)).await);
    let after_start = service.get_project(project_id).await.expect("project");
    assert_eq!(after_start.revision, 3);

    let late_allocations = vec![allocation(2, 1001, date(12), 420, 1)];
    let beyond = service
        .apply_timeclock_actuals_durable(
            project_id,
            &apply_request(Some(3)),
            &late_allocations,
            None,
        )
        .await
        .expect("evaluation outcome");
    match beyond {
        TimeclockApplyOutcome::Issues { project, issues } => {
            assert_eq!(project.revision, 3);
            assert!(issues.iter().any(|issue| issue.field == "status_date"));
        }
        other => panic!("expected status-date issue, got {other:?}"),
    }

    // Moving a link preserves the old inactive row and refuses reconciling
    // an already-applied allocation against a different activity.
    let applied = service
        .apply_timeclock_actuals_durable(
            project_id,
            &apply_request(Some(3)),
            &allocations,
            None,
        )
        .await
        .expect("apply succeeds");
    assert!(matches!(applied, TimeclockApplyOutcome::Applied { .. }));
    let rev = service
        .get_project(project_id)
        .await
        .map(|value| value.revision)
        .unwrap_or(0);
    let (moved_project, _, renewed) = service
        .confirm_timeclock_link_durable(
            project_id,
            Uuid::from_u128(1001),
            task_b,
            Uuid::from_u128(11),
            "reviewer",
            Some(rev),
        )
        .await
        .expect("link moved");
    assert!(!renewed);
    assert_eq!(moved_project.revision, rev + 1);
    let old_activity = service.get_task(task_a).await.expect("old activity");
    assert!(old_activity
        .meta
        .timeclock_links
        .iter()
        .any(|link| !link.active && link.deactivated_at.is_some()));
    let moved_conflict = service
        .apply_timeclock_actuals_durable(
            project_id,
            &apply_request(Some(rev + 1)),
            &allocations,
            None,
        )
        .await
        .expect("evaluation outcome");
    match moved_conflict {
        TimeclockApplyOutcome::Issues { issues, .. } => {
            assert!(issues.iter().any(|issue| issue.field == "timeclock_conflict"));
        }
        other => panic!("expected link-changed conflict, got {other:?}"),
    }

    // Move the link back to the original activity, then tamper with the stored
    // contribution and confirm the newer revision is refused for review.
    let current_rev = moved_project.revision;
    let (_, _, _) = service
        .confirm_timeclock_link_durable(
            project_id,
            Uuid::from_u128(1001),
            task_a,
            Uuid::from_u128(11),
            "reviewer",
            Some(current_rev),
        )
        .await
        .expect("link restored");
    let mut tampered = service.get_task(task_a).await.expect("old activity");
    if let Some(entry) = tampered
        .actual_work
        .iter_mut()
        .find(|entry| entry.is_timeclock_source())
    {
        entry.hours = 3.0;
    }
    ok(service
        .update_task_durable(tampered, Some(current_rev + 1))
        .await);
    let current = service.get_project(project_id).await.expect("project");
    let correction = vec![allocation(1, 1001, date(5), 390, 2)];
    let unreconciled = service
        .apply_timeclock_actuals_durable(
            project_id,
            &apply_request(Some(current.revision)),
            &correction,
            None,
        )
        .await
        .expect("evaluation outcome");
    match unreconciled {
        TimeclockApplyOutcome::Issues { issues, .. } => {
            assert!(issues.iter().any(|issue| issue.field == "timeclock_conflict"));
        }
        other => panic!("expected reconciliation conflict, got {other:?}"),
    }
    let untouched = service.get_task(task_a).await.expect("old activity");
    assert_eq!(
        untouched
            .actual_work
            .iter()
            .filter(|entry| entry.is_timeclock_source())
            .count(),
        1
    );
    assert!((minutes_to_hours(390) - 6.5).abs() < 0.001);
}
