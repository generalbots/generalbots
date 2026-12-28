//! #4273 — injected commit failures, restart/reload and idempotent import retry.

use super::durability_test_support::*;
use super::test_store::{InjectedFailure, TestSnapshotStore};
use super::*;

#[tokio::test]
async fn injected_commit_failures_keep_last_acknowledged_snapshot_and_reload() {
    let store = Arc::new(TestSnapshotStore::new());
    let service = ProjectService::with_test_store(store.clone());
    let (project_a, tasks_a, resources_a, assignments_a) = two_task_plan();
    let imported_a = ok(
        service
            .import_data_durable_checked(
                import_result(
                    project_a.clone(),
                    tasks_a.clone(),
                    resources_a.clone(),
                    assignments_a.clone(),
                ),
                None,
            )
            .await,
    );
    assert_eq!(imported_a.project.revision, 1);
    let (project_b, tasks_b, resources_b, assignments_b) = {
        let project = project(102, 12, "plan-b");
        let task_b = task(project.id, 211, "1");
        let res_b = resource(project.id, 311, "Crew B");
        let asg_b = assignment(411, &task_b, &res_b);
        (project, vec![task_b], vec![res_b], vec![asg_b])
    };
    let imported_b = ok(
        service
            .import_data_durable_checked(
                import_result(
                    project_b.clone(),
                    tasks_b.clone(),
                    resources_b.clone(),
                    assignments_b.clone(),
                ),
                None,
            )
            .await,
    );
    assert_eq!(imported_b.project.revision, 1);
    let writes_before_failure = store.writes().len();
    let org_b_revision = store.snapshot_revision(project_b.organization_id);
    let mut draft = tasks_a[0].clone();
    draft.name = "Draft finish date".to_string();
    draft.wbs = "9.9".to_string();
    draft.start_date = date(20);
    draft.end_date = date(22);

    store.fail_next(InjectedFailure::BeforeCommit);
    let before = storage_message(
        service
            .update_task_durable(draft.clone(), Some(1))
            .await,
    );
    assert!(before.contains("before commit"), "{before}");
    assert_eq!(store.writes().len(), writes_before_failure);
    assert_eq!(store.snapshot_revision(project_a.organization_id), Some(1));

    store.fail_next(InjectedFailure::DuringCommit);
    let during = storage_message(
        service
            .update_task_durable(draft.clone(), Some(1))
            .await,
    );
    assert!(during.contains("during commit"), "{during}");
    assert_eq!(store.writes().len(), writes_before_failure);
    assert_eq!(store.snapshot_revision(project_a.organization_id), Some(1));

    store.fail_next(InjectedFailure::TransientBeforeCommit);
    match service.update_task_durable(draft.clone(), Some(1)).await {
        Err(ProjectStoreError::TransientStorage(message)) => {
            assert!(message.contains("connection failure"), "{message}");
        }
        other => panic!("expected transient storage error, got {other:?}"),
    }
    assert_eq!(store.writes().len(), writes_before_failure);
    assert_eq!(store.snapshot_revision(project_b.organization_id), org_b_revision);
    assert_eq!(
        store.writes().last().map(|record| record.org_ids.clone()),
        Some(vec![project_b.organization_id])
    );

    let reloaded = ProjectService::with_test_store(store.clone());
    reloaded.load_from_db().await;
    assert_snapshot(
        &reloaded,
        project_a.id,
        &imported_a.project,
        &tasks_a,
        &resources_a,
        &assignments_a,
    )
    .await;
    assert_snapshot(
        &reloaded,
        project_b.id,
        &imported_b.project,
        &tasks_b,
        &resources_b,
        &assignments_b,
    )
    .await;

    let acknowledged_task = ok(
        reloaded
            .update_task_durable(draft.clone(), Some(1))
            .await,
    )
    .unwrap_or_else(|| panic!("task disappeared"));
    assert_eq!(acknowledged_task.name, "Draft finish date");
    assert_eq!(store.snapshot_revision(project_a.organization_id), Some(2));
    assert_eq!(store.snapshot_revision(project_b.organization_id), org_b_revision);
    let last_write = store
        .writes()
        .last()
        .cloned()
        .unwrap_or_else(|| panic!("expected retry write record"));
    assert_eq!(last_write.org_ids, vec![project_a.organization_id]);
    assert_eq!(last_write.revision, 2);

    let mut expected_tasks = tasks_a.clone();
    expected_tasks[0] = acknowledged_task;
    let mut expected_project = imported_a.project.clone();
    expected_project.revision = 2;
    let after_restart = ProjectService::with_test_store(store.clone());
    after_restart.load_from_db().await;
    assert_snapshot(
        &after_restart,
        project_a.id,
        &expected_project,
        &expected_tasks,
        &resources_a,
        &assignments_a,
    )
    .await;
    assert_snapshot(
        &after_restart,
        project_b.id,
        &imported_b.project,
        &tasks_b,
        &resources_b,
        &assignments_b,
    )
    .await;
}


#[tokio::test]
async fn import_retries_are_idempotent_and_leave_no_partial_revision() {
    let store = Arc::new(TestSnapshotStore::new());
    let service = ProjectService::with_test_store(store.clone());
    let (project, tasks, resources, assignments) = two_task_plan();
    let result = import_result(project, tasks.clone(), resources, assignments.clone());
    let org_id = result.project.organization_id;

    store.fail_next(InjectedFailure::BeforeCommit);
    assert!(storage_message(
        service
            .import_data_durable_checked(result.clone(), None)
            .await
    )
    .contains("before commit"));
    assert!(service.get_all_projects().await.is_empty());
    assert_eq!(store.snapshot_revision(org_id), None);
    assert!(store.writes().is_empty());

    let imported = ok(
        service
            .import_data_durable_checked(result.clone(), None)
            .await,
    );
    assert_eq!(imported.project.revision, 1);
    assert_eq!(imported.tasks.len(), tasks.len());
    assert_eq!(imported.assignments.len(), assignments.len());
    assert_eq!(store.writes().len(), 1);
    let attempts_after_commit = store.write_attempts();

    let mut duplicate = result.clone();
    duplicate.project.id = Uuid::from_u128(9_999);
    duplicate.project.revision = 0;
    duplicate.tasks.clear();
    let replay = ok(
        service
            .import_data_durable_checked(duplicate, Some(777))
            .await,
    );
    assert_eq!(replay.project.id, imported.project.id);
    assert_eq!(replay.project.revision, 1);
    assert_eq!(
        replay.tasks.iter().map(|task| task.id).collect::<Vec<_>>(),
        tasks.iter().map(|task| task.id).collect::<Vec<_>>()
    );
    assert_eq!(replay.assignments.len(), assignments.len());
    assert_eq!(store.writes().len(), 1);
    assert_eq!(store.write_attempts(), attempts_after_commit);
    assert_eq!(service.get_all_projects().await.len(), 1);

    let reloaded = ProjectService::with_test_store(store.clone());
    reloaded.load_from_db().await;
    assert_eq!(
        reloaded
            .get_projects_for_organization(org_id)
            .await
            .len(),
        1
    );
    assert_snapshot(
        &reloaded,
        imported.project.id,
        &imported.project,
        &tasks,
        &imported.resources,
        &assignments,
    )
    .await;
}

#[tokio::test]
async fn retried_create_acknowledges_existing_snapshot_without_resetting_children() {
    let store = Arc::new(TestSnapshotStore::new());
    let service = ProjectService::with_test_store(store.clone());
    let (project, tasks, _resources, _assignments) = two_task_plan();
    let created = ok(
        service
            .create_project_durable(project.clone())
            .await,
    );
    assert_eq!(created.revision, 1);

    for (index, task) in tasks.iter().enumerate() {
        ok(service
            .create_task_durable(task.clone(), Some((index + 1) as u64))
            .await);
    }
    let revision_after_children = service
        .get_project(project.id)
        .await
        .map(|current| current.revision)
        .expect("created project");
    assert_eq!(revision_after_children, 3);

    let mut retried = project.clone();
    retried.name = "lost-response retry".to_string();
    let acknowledged = ok(service.create_project_durable(retried).await);

    let stored = service.get_project(project.id).await.expect("project");
    assert_eq!(acknowledged.id, stored.id);
    assert_eq!(acknowledged.name, stored.name);
    assert_eq!(acknowledged.updated_at, stored.updated_at);
    assert_eq!(acknowledged.revision, revision_after_children);
    assert_eq!(acknowledged.name, project.name);
    let stored_task_ids: Vec<_> = service
        .get_tasks_for_project(project.id)
        .await
        .into_iter()
        .map(|task| task.id)
        .collect();
    assert_eq!(
        stored_task_ids,
        tasks.iter().map(|task| task.id).collect::<Vec<_>>()
    );
    assert!(service.get_resources_for_project(project.id).await.is_empty());
    assert!(service.get_assignments_for_project(project.id).await.is_empty());
    assert_eq!(store.writes().len(), 3);
}

