//! P01 — retained original source bytes survive durable storage, restart and
//! revision application, and never survive a failed commit or deletion.

use super::durability_test_support::*;
use super::test_store::{InjectedFailure, TestSnapshotStore};
use super::*;
use crate::revision::{apply_import, preview_import, revision_apply_key};

fn source_input(filename: &str, bytes: &[u8]) -> RetainedSourceInput {
    RetainedSourceInput {
        source_kind: "ms_project_xml".to_string(),
        filename: filename.to_string(),
        content_type: crate::retained_source::canonical_content_type("ms_project_xml")
            .to_string(),
        bytes: bytes.to_vec(),
    }
}

#[tokio::test]
async fn retained_original_source_is_tenant_bound_and_survives_cold_reopen() {
    let store = Arc::new(TestSnapshotStore::new());
    let service = ProjectService::with_test_store(store.clone());
    let (mut project, tasks, resources, assignments) = two_task_plan();
    project.settings.source_plan_id = Some("plan-4273".to_string());
    let org_id = project.organization_id;
    let project_id = project.id;
    let original = b"<?xml version=\"1.0\"?>\n<Project><Name>Original upload</Name></Project>\n";
    let result = import_result(project, tasks, resources, assignments);
    let stored = ok(
        service
            .import_data_durable_with_source(result, Some(source_input("original-plan.xml", original)))
            .await,
    );
    assert_eq!(stored.project.revision, 1);

    let retained = service
        .authorized_retained_source(project_id, org_id)
        .await
        .expect("retained source bound to project and tenant");
    assert_eq!(retained.project_id, project_id);
    assert_eq!(retained.organization_id, org_id);
    assert_eq!(retained.revision, 1);
    assert_eq!(retained.filename, "original-plan.xml");
    assert_eq!(retained.source_kind, "ms_project_xml");
    assert_eq!(retained.byte_len, original.len());
    assert_eq!(retained.decode_bytes().expect("verified bytes"), original.to_vec());
    assert!(service
        .authorized_retained_source(project_id, Uuid::new_v4())
        .await
        .is_none());

    let reopened = ProjectService::with_test_store(store.clone());
    reopened.load_from_db().await;
    let reopened_source = reopened
        .authorized_retained_source(project_id, org_id)
        .await
        .expect("retained source survives cold reopen");
    assert_eq!(reopened_source.revision, 1);
    assert_eq!(reopened_source.decode_bytes().expect("bytes"), original.to_vec());

    let snapshot = service
        .export_snapshot_json(org_id)
        .await
        .expect("snapshot exports");
    let restored = ProjectService::new();
    restored
        .load_snapshot_json(snapshot)
        .await
        .expect("snapshot loads");
    let restored_source = restored
        .authorized_retained_source(project_id, org_id)
        .await
        .expect("retained source round-trips through snapshot JSON");
    assert_eq!(restored_source.decode_bytes().expect("bytes"), original.to_vec());
    assert!(restored
        .authorized_retained_source(project_id, Uuid::new_v4())
        .await
        .is_none());
}

#[tokio::test]
async fn retained_source_rolls_back_with_failed_import_and_tracks_applied_revision() {
    let store = Arc::new(TestSnapshotStore::new());
    let service = ProjectService::with_test_store(store.clone());
    let (mut project, tasks, resources, assignments) = two_task_plan();
    project.settings.source_plan_id = Some("plan-4273".to_string());
    let org_id = project.organization_id;
    let project_id = project.id;
    let first_bytes = b"first original source";
    let failed_import = import_result(
        project.clone(),
        tasks.clone(),
        resources.clone(),
        assignments.clone(),
    );
    store.fail_next(InjectedFailure::BeforeCommit);
    let failure = storage_message(
        service
            .import_data_durable_with_source(
                failed_import,
                Some(source_input("first.xml", first_bytes)),
            )
            .await,
    );
    assert!(failure.contains("before commit"), "{failure}");
    assert!(service.get_all_projects().await.is_empty());
    assert!(service.retained_source(project_id).await.is_none());

    let stored = ok(
        service
            .import_data_durable_with_source(
                import_result(
                    project.clone(),
                    tasks.clone(),
                    resources.clone(),
                    assignments.clone(),
                ),
                Some(source_input("first.xml", first_bytes)),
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
    let current_project = service
        .get_project(project_id)
        .await
        .expect("current project");
    let current_tasks = service.get_tasks_for_project(project_id).await;
    let current_resources = service.get_resources_for_project(project_id).await;
    let current_assignments = service.get_assignments_for_project(project_id).await;
    let preview = preview_import(
        Some(&current_project),
        &current_tasks,
        &current_resources,
        &current_assignments,
        &incoming,
    );
    assert!(preview.can_apply_without_decisions);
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
    let second_bytes = b"second original source bytes";
    store.fail_next(InjectedFailure::BeforeCommit);
    let failure = storage_message(
        service
            .apply_revision_durable_with_source(
                project_id,
                Some(1),
                apply_key.clone(),
                output.clone(),
                Some(source_input("second.xml", second_bytes)),
            )
            .await,
    );
    assert!(failure.contains("before commit"), "{failure}");
    let unchanged = service
        .authorized_retained_source(project_id, org_id)
        .await
        .expect("old source still retained");
    assert_eq!(unchanged.revision, 1);
    assert_eq!(
        unchanged.decode_bytes().expect("old bytes"),
        first_bytes.to_vec()
    );
    assert_eq!(
        service
            .get_project(project_id)
            .await
            .map(|project| project.revision),
        Some(1)
    );

    let applied = ok(
        service
            .apply_revision_durable_with_source(
                project_id,
                Some(1),
                apply_key,
                output,
                Some(source_input("second.xml", second_bytes)),
            )
            .await,
    );
    assert_eq!(applied.revision, 2);
    let retained = service
        .authorized_retained_source(project_id, org_id)
        .await
        .expect("new source retained");
    assert_eq!(retained.revision, 2);
    assert_eq!(retained.filename, "second.xml");
    assert_eq!(
        retained.decode_bytes().expect("new bytes"),
        second_bytes.to_vec()
    );

    let reopened = ProjectService::with_test_store(store.clone());
    reopened.load_from_db().await;
    let reopened_source = reopened
        .authorized_retained_source(project_id, org_id)
        .await
        .expect("applied source survives reopen");
    assert_eq!(reopened_source.revision, 2);
    assert_eq!(
        reopened_source.decode_bytes().expect("new bytes"),
        second_bytes.to_vec()
    );

    assert!(ok(service.delete_project_durable(project_id, Some(2)).await));
    assert!(service.retained_source(project_id).await.is_none());
    let after_delete = ProjectService::with_test_store(store.clone());
    after_delete.load_from_db().await;
    assert!(after_delete.retained_source(project_id).await.is_none());
}
