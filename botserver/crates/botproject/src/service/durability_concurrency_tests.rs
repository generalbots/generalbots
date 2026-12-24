//! #4273 — concurrent editors, reversed write completion and stale deletes.

use super::durability_test_support::*;
use super::test_store::TestSnapshotStore;
use super::*;

#[tokio::test]
async fn concurrent_editors_conflict_and_reversed_write_completion_keeps_newest() {
    let store = Arc::new(TestSnapshotStore::new());
    let service = ProjectService::with_test_store(store.clone());
    let (project, tasks, resources, assignments) = two_task_plan();
    let imported = ok(
        service
            .import_data_durable_checked(
                import_result(project, tasks.clone(), resources.clone(), assignments.clone()),
                None,
            )
            .await,
    );
    let second_editor = ProjectService::with_test_store(store.clone());
    second_editor.load_from_db().await;
    let mut first = tasks[0].clone();
    first.name = "Editor A".to_string();
    let acknowledged = ok(service.update_task_durable(first.clone(), Some(1)).await)
        .unwrap_or_else(|| panic!("task missing"));
    assert_eq!(store.snapshot_revision(imported.project.organization_id), Some(2));

    let mut stale = tasks[0].clone();
    stale.name = "Editor B draft".to_string();
    stale.end_date = date(28);
    match service.update_task_durable(stale.clone(), Some(1)).await {
        Err(ProjectStoreError::Conflict {
            project_id,
            expected,
            actual,
        }) => {
            assert_eq!(project_id, imported.project.id);
            assert_eq!(expected, 1);
            assert_eq!(actual, 2);
        }
        other => panic!("expected revision conflict, got {other:?}"),
    }
    let current = service
        .get_task(first.id)
        .await
        .unwrap_or_else(|| panic!("task missing"));
    assert_eq!(current.name, "Editor A");
    assert_eq!(current.end_date, first.end_date);
    assert_eq!(stale.name, "Editor B draft");
    assert_eq!(
        service
            .get_project(imported.project.id)
            .await
            .map(|project| project.revision),
        Some(2)
    );

    let mut late = tasks[0].clone();
    late.name = "Late editor".to_string();
    match second_editor.update_task_durable(late, Some(1)).await {
        Err(ProjectStoreError::StaleSnapshot {
            org_id,
            attempted,
            actual,
        }) => {
            assert_eq!(org_id, imported.project.organization_id);
            assert_eq!(attempted, 2);
            assert_eq!(actual, 2);
        }
        other => panic!("expected stale snapshot rejection, got {other:?}"),
    }
    assert_eq!(
        second_editor
            .get_task(first.id)
            .await
            .map(|task| task.name),
        Some("Editor A".to_string())
    );

    let mut newer_project = imported.project.clone();
    newer_project.revision = 5;
    let mut newer_tasks = tasks.clone();
    newer_tasks[0] = acknowledged.clone();
    let newer_snapshot = OrgSnapshot {
        revision: 5,
        projects: vec![newer_project.clone()],
        tasks: newer_tasks,
        resources: resources.clone(),
        assignments: assignments.clone(),
        ..OrgSnapshot::default()
    };
    let older_snapshot = OrgSnapshot {
        revision: 4,
        projects: vec![imported.project.clone()],
        tasks: tasks.clone(),
        resources: resources.clone(),
        assignments: assignments.clone(),
        ..OrgSnapshot::default()
    };
    let org_id = imported.project.organization_id;
    let mut grouped = HashMap::new();
    grouped.insert(org_id, (5, newer_snapshot));
    ok(store.write_org_rows(grouped));
    let mut grouped = HashMap::new();
    grouped.insert(org_id, (4, older_snapshot));
    match store.write_org_rows(grouped) {
        Err(ProjectStoreError::StaleSnapshot {
            org_id: stale_org,
            attempted,
            actual,
        }) => {
            assert_eq!(stale_org, org_id);
            assert_eq!(attempted, 4);
            assert_eq!(actual, 5);
        }
        other => panic!("expected reversed write to be rejected, got {other:?}"),
    }
    assert_eq!(store.snapshot_revision(org_id), Some(5));
    let reloaded = ProjectService::with_test_store(store.clone());
    reloaded.load_from_db().await;
    assert_eq!(
        reloaded
            .get_project(imported.project.id)
            .await
            .map(|project| project.revision),
        Some(5)
    );
    assert_eq!(
        reloaded.get_task(first.id).await.map(|task| task.name),
        Some("Editor A".to_string())
    );
    let mut expected_tasks = tasks.clone();
    expected_tasks[0].name = "Editor A".to_string();
    assert_snapshot(
        &reloaded,
        imported.project.id,
        &newer_project,
        &expected_tasks,
        &resources,
        &assignments,
    )
    .await;
}


#[tokio::test]
async fn stale_delete_operations_conflict_and_keep_project_intact() {
    let store = Arc::new(TestSnapshotStore::new());
    let service = ProjectService::with_test_store(store.clone());
    let (project, tasks, resources, assignments) = two_task_plan();
    let imported = ok(
        service
            .import_data_durable_checked(
                import_result(project, tasks.clone(), resources.clone(), assignments.clone()),
                None,
            )
            .await,
    );
    let task_id = tasks[1].id;
    let resource_id = resources[0].id;
    match service.delete_task_durable(task_id, Some(0)).await {
        Err(ProjectStoreError::Conflict {
            project_id,
            expected,
            actual,
        }) => {
            assert_eq!(project_id, imported.project.id);
            assert_eq!(expected, 0);
            assert_eq!(actual, 1);
        }
        other => panic!("expected stale task delete conflict, got {other:?}"),
    }
    assert!(service.get_task(task_id).await.is_some());
    assert_eq!(store.snapshot_revision(imported.project.organization_id), Some(1));

    assert_eq!(ok(service.delete_task_durable(task_id, Some(1)).await), true);
    assert!(service.get_task(task_id).await.is_none());
    assert_eq!(store.snapshot_revision(imported.project.organization_id), Some(2));
    match service.delete_resource_durable(resource_id, Some(1)).await {
        Err(ProjectStoreError::Conflict { expected, actual, .. }) => {
            assert_eq!(expected, 1);
            assert_eq!(actual, 2);
        }
        other => panic!("expected stale resource delete conflict, got {other:?}"),
    }
    assert!(service.get_resource(resource_id).await.is_some());

    assert_eq!(
        ok(service.delete_resource_durable(resource_id, Some(2)).await),
        true
    );
    assert!(service.get_resource(resource_id).await.is_none());
    assert_eq!(store.snapshot_revision(imported.project.organization_id), Some(3));
    match service.delete_project_durable(imported.project.id, Some(2)).await {
        Err(ProjectStoreError::Conflict { expected, actual, .. }) => {
            assert_eq!(expected, 2);
            assert_eq!(actual, 3);
        }
        other => panic!("expected stale project delete conflict, got {other:?}"),
    }
    assert!(service.get_project(imported.project.id).await.is_some());

    assert_eq!(
        ok(service
            .delete_project_durable(imported.project.id, Some(3))
            .await),
        true
    );
    let restarted = ProjectService::with_test_store(store);
    restarted.load_from_db().await;
    assert!(restarted.get_project(imported.project.id).await.is_none());
    assert!(restarted.get_task(tasks[0].id).await.is_none());
    assert!(
        restarted
            .get_assignments_for_project(imported.project.id)
            .await
            .is_empty()
    );
}
