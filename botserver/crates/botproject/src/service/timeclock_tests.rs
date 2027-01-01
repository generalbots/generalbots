//! #4533 — Timeclock workday preview, apply-once, correction and durability.

use super::durability_test_support::*;
use super::test_store::{InjectedFailure, TestSnapshotStore};
use super::*;
use bottimeclock::allocation::{
    AllocationStatus, TimeclockAllocation,
};
use crate::timeclock::evaluate_timeclock;
use crate::timeclock::TimeclockEvaluateInput;
use crate::timeclock_types::ApplyTimeclockActualsRequest;
use chrono::NaiveDate;

fn allocation(
    id: u128,
    source_task_id: u128,
    employee: u128,
    workday: NaiveDate,
    minutes: u32,
    revision: u64,
    status: AllocationStatus,
) -> TimeclockAllocation {
    TimeclockAllocation {
        id: Uuid::from_u128(id),
        branch_id: Uuid::from_u128(77),
        source_task_id: Uuid::from_u128(source_task_id),
        employee_id: Uuid::from_u128(employee),
        workday,
        minutes,
        revision,
        status,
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

async fn prepared_project(
    service: &ProjectService,
) -> (Project, Vec<ProjectTask>) {
    let (mut project, mut tasks, resources, assignments) = two_task_plan();
    project.status_date = Some(date(10));
    tasks[0].name = "Deploy A".to_string();
    tasks[1].name = "Deploy B".to_string();
    tasks[0].actual_start = Some(date(1));
    tasks[1].actual_start = Some(date(1));
    let stored = ok(
        service
            .import_data_durable(import_result(
                project,
                tasks.clone(),
                resources,
                assignments,
            ))
            .await,
    );
    (stored.project, tasks)
}

async fn link(service: &ProjectService, source: Uuid, activity: Uuid, token: u64, rev: u64) {
    let (_, _, _) = service
        .confirm_timeclock_link_durable(
            Uuid::from_u128(101),
            source,
            activity,
            Uuid::from_u128(token.into()),
            "reviewer",
            Some(rev),
        )
        .await
        .expect("link confirmed");
}

#[test]
fn preview_groups_confirmed_minutes_and_hides_attendance_details() {
    let (mut project, mut tasks, _, _) = two_task_plan();
    project.status_date = Some(date(10));
    tasks[0].name = "Design".to_string();
    tasks[1].name = "Design".to_string();
    let activity_a = tasks[0].id;
    let activity_b = tasks[1].id;
    let source_a = Uuid::from_u128(1001);
    let source_b = Uuid::from_u128(1002);
    let source_unlinked = Uuid::from_u128(1003);
    let now = Utc::now();
    tasks[0].meta.timeclock_links.push(crate::timeclock_types::TimeclockSourceLink {
        source_task_id: source_a,
        activity_id: activity_a,
        confirmed_by: Uuid::from_u128(9),
        confirmed_by_name: "reviewer".to_string(),
        confirmed_at: now,
        active: true,
        deactivated_at: None,
    });
    tasks[1].meta.timeclock_links.push(crate::timeclock_types::TimeclockSourceLink {
        source_task_id: source_b,
        activity_id: activity_b,
        confirmed_by: Uuid::from_u128(9),
        confirmed_by_name: "reviewer".to_string(),
        confirmed_at: now,
        active: true,
        deactivated_at: None,
    });

    let allocations = vec![
        allocation(1, 1001, 501, date(5), 240, 1, AllocationStatus::Confirmed),
        allocation(2, 1001, 502, date(5), 180, 1, AllocationStatus::Confirmed),
        allocation(3, 1002, 501, date(5), 60, 1, AllocationStatus::Confirmed),
        allocation(4, 1002, 502, date(5), 120, 1, AllocationStatus::OpenShift),
        allocation(5, 1002, 502, date(5), 15, 1, AllocationStatus::Break),
        allocation(6, 1002, 502, date(5), 20, 1, AllocationStatus::Unassigned),
        allocation(7, 1003, 501, date(5), 30, 1, AllocationStatus::Confirmed),
    ];
    let evaluation = evaluate_timeclock(TimeclockEvaluateInput {
        project: &project,
        tasks: &tasks,
        allocations: &allocations,
        status_date: project.status_date,
        filter_workday: None,
        can_review: true,
        actor: None,
        now,
    });
    assert_eq!(evaluation.preview.rows.len(), 2);
    let row_a = evaluation
        .preview
        .rows
        .iter()
        .find(|row| row.activity_id == activity_a)
        .expect("activity A row");
    assert_eq!(row_a.confirmed_minutes, 420);
    assert!((row_a.confirmed_hours - 7.0).abs() < 0.001);
    assert!((row_a.proposed_total_hours - 7.0).abs() < 0.001);
    assert_eq!(row_a.allocation_count, 2);
    assert_eq!(row_a.worker_count, 2);
    assert_eq!(row_a.status, "ready");
    let row_b = evaluation
        .preview
        .rows
        .iter()
        .find(|row| row.activity_id == activity_b)
        .expect("activity B row");
    assert_eq!(row_b.confirmed_minutes, 60);
    assert!((row_b.confirmed_hours - 1.0).abs() < 0.001);
    assert_eq!(evaluation.preview.unassigned.len(), 1);
    assert_eq!(
        evaluation.preview.unassigned[0].source_task_id,
        source_unlinked
    );
    let serialized = serde_json::to_string(&evaluation.preview).expect("serialize preview");
    assert!(!serialized.contains("employee"));
    assert!(!serialized.contains(&Uuid::from_u128(501).to_string()));
    assert!(!serialized.contains(&Uuid::from_u128(502).to_string()));
}

#[tokio::test]
async fn apply_once_correction_manual_preservation_and_restart_replay() {
    let store = Arc::new(TestSnapshotStore::new());
    let service = ProjectService::with_test_store(store.clone());
    let (project, tasks) = prepared_project(&service).await;
    let project_id = project.id;
    let task_a = tasks[0].id;
    let task_b = tasks[1].id;
    let source_a = Uuid::from_u128(1001);
    let source_b = Uuid::from_u128(1002);

    link(&service, source_a, task_a, 11, 1).await;
    link(&service, source_b, task_b, 11, 2).await;
    let (_, _, idempotent) = service
        .confirm_timeclock_link_durable(
            project_id,
            source_a,
            task_a,
            Uuid::from_u128(11),
            "reviewer",
            Some(3),
        )
        .await
        .expect("same link reused");
    assert!(idempotent);

    let manual_a = task_a;
    {
        let mut updated = service.get_task(manual_a).await.expect("task A");
        updated.actual_work = vec![
            DailyActualWork::manual(date(5), 2.0),
            DailyActualWork::manual(date(6), 3.0),
        ];
        updated.actual_hours = Some(5.0);
        ok(service.update_task_durable(updated, Some(3)).await);
    }
    let after_manual = service.get_project(project_id).await.expect("project");
    assert_eq!(after_manual.revision, 4);

    let allocations = vec![
        allocation(1, 1001, 501, date(5), 420, 1, AllocationStatus::Confirmed),
        allocation(2, 1002, 501, date(5), 60, 1, AllocationStatus::Confirmed),
    ];
    let outcome = service
        .apply_timeclock_actuals_durable(
            project_id,
            &apply_request(Some(4)),
            &allocations,
            Some(Uuid::from_u128(99)),
        )
        .await
        .expect("apply succeeds");
    match outcome {
        TimeclockApplyOutcome::Applied {
            project,
            applied_count,
            skipped_count,
            ..
        } => {
            assert_eq!(project.revision, 5);
            assert_eq!(applied_count, 2);
            assert_eq!(skipped_count, 0);
        }
        other => panic!("expected applied, got {other:?}"),
    }
    let a_after = service.get_task(manual_a).await.expect("task A");
    assert_eq!(a_after.actual_work.len(), 3);
    assert!((a_after.actual_hours.unwrap_or(0.0) - 12.0).abs() < 0.001);
    let b_after = service.get_task(task_b).await.expect("task B");
    assert!((b_after.actual_hours.unwrap_or(0.0) - 1.0).abs() < 0.001);

    let reopened = ProjectService::with_test_store(store.clone());
    reopened.load_from_db().await;
    let reopened_a = reopened.get_task(manual_a).await.expect("reopened task A");
    assert!((reopened_a.actual_hours.unwrap_or(0.0) - 12.0).abs() < 0.001);
    assert_eq!(
        reopened_a
            .meta
            .timeclock_applied
            .iter()
            .map(|record| record.revision)
            .collect::<Vec<_>>(),
        vec![1]
    );

    // A lost-response replay carries the old revision and must add zero.
    let replay = service
        .apply_timeclock_actuals_durable(
            project_id,
            &apply_request(Some(4)),
            &allocations,
            Some(Uuid::from_u128(99)),
        )
        .await
        .expect("replay succeeds");
    match replay {
        TimeclockApplyOutcome::NoOp {
            project,
            applied_count,
            skipped_count,
        } => {
            assert_eq!(project.revision, 5);
            assert_eq!(applied_count, 0);
            assert_eq!(skipped_count, 2);
        }
        other => panic!("expected no-op replay, got {other:?}"),
    }
    let unchanged_a = service.get_task(manual_a).await.expect("task A");
    assert!((unchanged_a.actual_hours.unwrap_or(0.0) - 12.0).abs() < 0.001);

    // Revising A from 7h to 6.5h replaces only its source contribution.
    let correction = vec![
        allocation(1, 1001, 501, date(5), 390, 2, AllocationStatus::Confirmed),
        allocation(2, 1002, 501, date(5), 60, 1, AllocationStatus::Confirmed),
    ];
    let corrected = service
        .apply_timeclock_actuals_durable(
            project_id,
            &apply_request(Some(5)),
            &correction,
            Some(Uuid::from_u128(99)),
        )
        .await
        .expect("correction succeeds");
    match corrected {
        TimeclockApplyOutcome::Applied {
            project,
            applied_count,
            skipped_count,
            ..
        } => {
            assert_eq!(project.revision, 6);
            assert_eq!(applied_count, 1);
            assert_eq!(skipped_count, 1);
        }
        other => panic!("expected correction applied, got {other:?}"),
    }
    let a_corrected = service.get_task(manual_a).await.expect("task A");
    assert!((a_corrected.actual_hours.unwrap_or(0.0) - 11.5).abs() < 0.001);
    assert!(a_corrected
        .actual_work
        .iter()
        .any(|entry| entry.date == date(6) && (entry.hours - 3.0).abs() < 0.001));
    assert_eq!(
        a_corrected
            .actual_work
            .iter()
            .filter(|entry| entry.date == date(5))
            .count(),
        2,
        "manual 2h entry and corrected 6.5h source entry stay distinct"
    );
    let b_corrected = service.get_task(task_b).await.expect("task B");
    assert!((b_corrected.actual_hours.unwrap_or(0.0) - 1.0).abs() < 0.001);

    // Withdrawing all of B's minutes must block A's correction too.
    let mut next = vec![allocation(
        1, 1001, 501, date(5), 360, 3, AllocationStatus::Confirmed,
    )];
    let missing = service
        .apply_timeclock_actuals_durable(project_id, &apply_request(Some(6)), &next, None)
        .await
        .expect("missing source requires review");
    assert!(matches!(missing, TimeclockApplyOutcome::Issues { .. }));
    assert_eq!(service.get_project(project_id).await.expect("project").revision, 6);
    let mut other_day = apply_request(Some(6));
    other_day.workday = Some(date(6));
    let unrelated = service
        .apply_timeclock_actuals_durable(project_id, &other_day, &[], None)
        .await
        .expect("unrelated day");
    assert!(matches!(unrelated, TimeclockApplyOutcome::NoOp { .. }));

    // Stale revision refuses the next correction atomically.
    next.push(allocations[1].clone());
    let stale = service
        .apply_timeclock_actuals_durable(
            project_id,
            &apply_request(Some(5)),
            &next,
            Some(Uuid::from_u128(99)),
        )
        .await;
    assert!(matches!(
        stale,
        Err(TrackingServiceError::Storage(
            ProjectStoreError::Conflict { .. }
        ))
    ));
    let unchanged = service.get_task(manual_a).await.expect("task A");
    assert!((unchanged.actual_hours.unwrap_or(0.0) - 11.5).abs() < 0.001);

    // Injected failed write never publishes or marks the revision applied.
    store.fail_next(InjectedFailure::BeforeCommit);
    let failed = service
        .apply_timeclock_actuals_durable(
            project_id,
            &apply_request(Some(6)),
            &next,
            Some(Uuid::from_u128(99)),
        )
        .await;
    assert!(matches!(
        failed,
        Err(TrackingServiceError::Storage(
            ProjectStoreError::Storage(_)
        ))
    ));
    assert_eq!(
        service.get_project(project_id).await.map(|value| value.revision),
        Some(6)
    );
    let retried = service
        .apply_timeclock_actuals_durable(
            project_id,
            &apply_request(Some(6)),
            &next,
            Some(Uuid::from_u128(99)),
        )
        .await
        .expect("retry after failed save succeeds");
    assert!(matches!(retried, TimeclockApplyOutcome::Applied { .. }));
    let a_final = service.get_task(manual_a).await.expect("task A");
    assert!((a_final.actual_hours.unwrap_or(0.0) - 11.0).abs() < 0.001);
}

