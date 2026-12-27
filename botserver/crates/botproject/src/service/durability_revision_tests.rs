//! P07 — runtime apply/restore of a durable revision with cold reopen.

use super::durability_test_support::*;
use super::test_store::{InjectedFailure, TestSnapshotStore};
use super::*;
use crate::revision::{
    apply_import, preview_import, revision_apply_key,
};

#[tokio::test]
async fn durable_revision_apply_restore_replay_and_failure_are_atomic() {
    let store = Arc::new(TestSnapshotStore::new());
    let service = ProjectService::with_test_store(store.clone());
    let (mut project, tasks, resources, assignments) = two_task_plan();
    project.settings.source_plan_id = Some("plan-4273".to_string());
    let base = import_result(
        project.clone(),
        tasks.clone(),
        resources.clone(),
        assignments.clone(),
    );
    let stored = ok(service.import_data_durable_checked(base, None).await);
    assert_eq!(stored.project.revision, 1);
    assert_eq!(stored.project.settings.source_plan_id.as_deref(), Some("plan-4273"));

    let mut incoming_project = project.clone();
    incoming_project.name = "Project 101 revised".to_string();
    let mut incoming_tasks = tasks.clone();
    incoming_tasks[0].name = "Task 201 revised".to_string();
    let incoming = import_result(
        incoming_project,
        incoming_tasks,
        resources.clone(),
        assignments.clone(),
    );

    let current_project = service
        .get_project(project.id)
        .await
        .expect("current project");
    let current_tasks = service.get_tasks_for_project(project.id).await;
    let current_resources = service.get_resources_for_project(project.id).await;
    let current_assignments = service.get_assignments_for_project(project.id).await;
    let preview = preview_import(
        Some(&current_project),
        &current_tasks,
        &current_resources,
        &current_assignments,
        &incoming,
    );
    assert!(
        preview.can_apply_without_decisions,
        "unexpected blockers: {:?}",
        preview.blocking_issues
    );
    let output = apply_import(
        &current_project,
        &current_tasks,
        &current_resources,
        &current_assignments,
        &incoming,
        &[],
    )
    .expect("revision output");
    let apply_key = revision_apply_key(project.id, &incoming);
    let applied = ok(
        service
            .apply_revision_durable(
                project.id,
                Some(current_project.revision),
                apply_key.clone(),
                output,
            )
            .await,
    );
    assert_eq!(applied.revision, 2);
    assert!(!applied.idempotent);
    let rollback_id = applied.rollback_id.expect("rollback record id");
    assert_eq!(store.snapshot_revision(project.organization_id), Some(2));

    let reopened = ProjectService::with_test_store(store.clone());
    reopened.load_from_db().await;
    let reopened_project = reopened
        .get_project(project.id)
        .await
        .expect("reopened project");
    assert_eq!(reopened_project.revision, 2);
    assert_eq!(reopened_project.name, "Project 101 revised");
    let reopened_tasks = reopened.get_tasks_for_project(project.id).await;
    assert_eq!(
        reopened_tasks
            .iter()
            .find(|task| task.id == tasks[0].id)
            .map(|task| task.name.as_str()),
        Some("Task 201 revised")
    );
    let reopened_resources = reopened.get_resources_for_project(project.id).await;
    let reopened_assignments = reopened.get_assignments_for_project(project.id).await;

    let replay_output = apply_import(
        &reopened_project,
        &reopened_tasks,
        &reopened_resources,
        &reopened_assignments,
        &incoming,
        &[],
    )
    .expect("replay output");
    let replay = ok(
        service
            .apply_revision_durable(
                project.id,
                Some(reopened_project.revision),
                apply_key,
                replay_output,
            )
            .await,
    );
    assert!(replay.idempotent);
    assert_eq!(replay.revision, 2);
    assert_eq!(replay.rollback_id, None);
    assert_eq!(
        replay.tasks.len(),
        reopened_tasks.len(),
        "reimport creates no duplicate entities"
    );

    let mut blocked_project = project.clone();
    blocked_project.name = "Blocked revision".to_string();
    let mut blocked_tasks = tasks.clone();
    blocked_tasks[0].name = "Blocked change".to_string();
    let blocked = import_result(
        blocked_project,
        blocked_tasks,
        resources.clone(),
        assignments.clone(),
    );
    let blocked_output = apply_import(
        &reopened_project,
        &reopened_tasks,
        &reopened_resources,
        &reopened_assignments,
        &blocked,
        &[],
    )
    .expect("blocked output");
    let blocked_key = revision_apply_key(project.id, &blocked);
    store.fail_next(InjectedFailure::BeforeCommit);
    let failure = storage_message(
        service
            .apply_revision_durable(project.id, Some(2), blocked_key, blocked_output)
            .await,
    );
    assert!(failure.contains("before commit"), "{failure}");
    let intact_project = service
        .get_project(project.id)
        .await
        .expect("intact project");
    assert_eq!(intact_project.revision, 2);
    assert_eq!(intact_project.name, "Project 101 revised");
    let intact_task = service
        .get_task(tasks[0].id)
        .await
        .expect("intact task");
    assert_eq!(intact_task.name, "Task 201 revised");
    assert_eq!(store.snapshot_revision(project.organization_id), Some(2));

    let restored = ok(
        service
            .restore_revision_rollback_durable(project.id, rollback_id, Some(2))
            .await,
    )
    .expect("rollback record exists");
    assert_eq!(restored.revision, 3);
    assert_eq!(restored.project.name, "Project 101");
    assert_eq!(
        restored
            .tasks
            .iter()
            .find(|task| task.id == tasks[0].id)
            .map(|task| task.name.as_str()),
        Some("Task 201")
    );

    let after_restore = ProjectService::with_test_store(store.clone());
    after_restore.load_from_db().await;
    assert_eq!(
        after_restore
            .get_project(project.id)
            .await
            .map(|project| project.revision),
        Some(3)
    );
    assert_eq!(
        after_restore
            .get_task(tasks[0].id)
            .await
            .map(|task| task.name),
        Some("Task 201".to_string())
    );
}

#[tokio::test]
async fn revision_base_requirement_and_rollback_failure_and_restore_are_atomic() {
    let store = Arc::new(TestSnapshotStore::new());
    let service = ProjectService::with_test_store(store.clone());
    let (mut project, tasks, resources, assignments) = two_task_plan();
    project.settings.source_plan_id = Some("plan-4273".to_string());
    project.settings.source_kind = Some("ms_project_xml".to_string());
    let org_id = project.organization_id;
    let project_id = project.id;
    let original_xml = b"<?xml version=\"1.0\"?><Project><Name>base</Name></Project>";
    let base = import_result(
        project.clone(),
        tasks.clone(),
        resources.clone(),
        assignments.clone(),
    );
    let stored = ok(
        service
            .import_data_durable_with_source(
                base,
                Some(RetainedSourceInput {
                    source_kind: "ms_project_xml".to_string(),
                    filename: "base.xml".to_string(),
                    content_type: "application/xml".to_string(),
                    bytes: original_xml.to_vec(),
                }),
            )
            .await,
    );
    assert_eq!(stored.project.revision, 1);

    let mut incoming_project = project.clone();
    incoming_project.name = "Project 101 revised".to_string();
    let mut incoming_tasks = tasks.clone();
    incoming_tasks[0].name = "Task 201 revised".to_string();
    let incoming = import_result(
        incoming_project,
        incoming_tasks,
        resources.clone(),
        assignments.clone(),
    );
    let current_project = service.get_project(project_id).await.expect("current");
    let current_tasks = service.get_tasks_for_project(project_id).await;
    let current_resources = service.get_resources_for_project(project_id).await;
    let current_assignments = service.get_assignments_for_project(project_id).await;
    let output = apply_import(
        &current_project,
        &current_tasks,
        &current_resources,
        &current_assignments,
        &incoming,
        &[],
    )
    .expect("revision output");
    let apply_key = revision_apply_key(project_id, &incoming);
    let writes_before = store.writes().len();
    let missing_base = service
        .apply_revision_durable(project_id, None, apply_key.clone(), output.clone())
        .await
        .expect_err("missing base revision must refuse before write");
    assert!(matches!(
        missing_base,
        ProjectStoreError::BaseRevisionRequired
    ));
    assert_eq!(store.writes().len(), writes_before);
    assert_eq!(
        service.get_project(project_id).await.expect("project").revision,
        1
    );
    assert_eq!(
        service
            .authorized_retained_source(project_id, org_id)
            .await
            .expect("source")
            .decode_bytes()
            .expect("bytes"),
        original_xml.to_vec()
    );

    let revision_xml = b"<?xml version=\"1.0\"?><Project><Name>revised</Name></Project>";
    let applied = ok(
        service
            .apply_revision_durable_with_source(
                project_id,
                Some(1),
                apply_key,
                output,
                Some(RetainedSourceInput {
                    source_kind: "ms_project_xml".to_string(),
                    filename: "revision.xml".to_string(),
                    content_type: "application/xml".to_string(),
                    bytes: revision_xml.to_vec(),
                }),
            )
            .await,
    );
    assert_eq!(applied.revision, 2);
    let rollback_id = applied.rollback_id.expect("rollback id");
    assert_eq!(
        service
            .authorized_retained_source(project_id, org_id)
            .await
            .expect("revision source")
            .source_kind,
        "ms_project_xml"
    );

    let missing_restore_base = service
        .restore_revision_rollback_durable(project_id, rollback_id, None)
        .await
        .expect_err("restore requires base revision");
    assert!(matches!(
        missing_restore_base,
        ProjectStoreError::BaseRevisionRequired
    ));
    let stale_restore = service
        .restore_revision_rollback_durable(project_id, rollback_id, Some(1))
        .await
        .expect_err("stale restore base is refused");
    assert!(matches!(
        stale_restore,
        ProjectStoreError::Conflict {
            expected: 1,
            actual: 2,
            ..
        }
    ));
    assert_eq!(
        service.get_project(project_id).await.expect("project").revision,
        2
    );

    store.fail_next(InjectedFailure::BeforeCommit);
    let failure = storage_message(
        service
            .restore_revision_rollback_durable(project_id, rollback_id, Some(2))
            .await,
    );
    assert!(failure.contains("before commit"), "{failure}");
    let intact = service.get_project(project_id).await.expect("intact");
    assert_eq!(intact.revision, 2);
    assert_eq!(intact.name, "Project 101 revised");
    assert!(intact
        .revision_rollbacks
        .iter()
        .any(|record| record.id == rollback_id));
    assert_eq!(
        service
            .authorized_retained_source(project_id, org_id)
            .await
            .expect("source")
            .decode_bytes()
            .expect("bytes"),
        revision_xml.to_vec()
    );

    let restored = ok(
        service
            .restore_revision_rollback_durable(project_id, rollback_id, Some(2))
            .await,
    )
    .expect("rollback record exists");
    assert_eq!(restored.revision, 3);
    assert_eq!(restored.rollback_id, None);
    assert_eq!(restored.project.name, "Project 101");
    assert_eq!(
        restored.project.settings.source_kind.as_deref(),
        Some("ms_project_xml")
    );
    assert!(!restored
        .project
        .revision_rollbacks
        .iter()
        .any(|record| record.id == rollback_id));
    assert!(service
        .authorized_retained_source(project_id, org_id)
        .await
        .is_none());
    assert!(service
        .restore_revision_rollback_durable(project_id, rollback_id, Some(3))
        .await
        .expect("lookup succeeds")
        .is_none());
    let xml_copy = crate::export::export_ms_project_xml(
        &restored.project,
        &restored.tasks,
        &restored.resources,
        &restored.assignments,
    )
    .expect("restored plan exports regenerated XML");
    assert!(xml_copy.contains("<Name>Project 101</Name>"));
}
