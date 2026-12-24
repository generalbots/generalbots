//! P03 — durable byte-preserving XML rename keeps task, project revision and
//! patched candidate atomic, survives restart and refuses stale evidence.
use super::durability_test_support::*;
use super::test_store::{InjectedFailure, TestSnapshotStore};
use super::*;

const XML_SOURCE: &[u8] = br#"<?xml version="1.0" encoding="UTF-8"?>
<!-- source comment kept -->
<Project xmlns="http://schemas.microsoft.com/project">
  <Tasks>
    <Task><UID>201</UID><Name>Task 201</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><ExtendedAttribute><FieldID>1</FieldID><Value>keep</Value></ExtendedAttribute></Task>
    <Task><UID>202</UID><Name>Task 202</Name><WBS>1.2</WBS><OutlineLevel>2</OutlineLevel></Task>
  </Tasks>
</Project>"#;

fn source_input() -> RetainedSourceInput {
    RetainedSourceInput {
        source_kind: "ms_project_xml".to_string(),
        filename: "retained-plan.xml".to_string(),
        content_type: crate::retained_source::canonical_content_type("ms_project_xml").to_string(),
        bytes: XML_SOURCE.to_vec(),
    }
}

#[tokio::test]
async fn durable_xml_rename_is_atomic_survives_reopen_and_refuses_stale_candidate() {
    let store = Arc::new(TestSnapshotStore::new());
    let service = ProjectService::with_test_store(store.clone());
    let (mut project, tasks, resources, assignments) = two_task_plan();
    project.settings.source_plan_id = Some("plan-p03".to_string());
    project.settings.source_kind = Some("ms_project_xml".to_string());
    let org_id = project.organization_id;
    let project_id = project.id;
    let task_201 = tasks
        .iter()
        .find(|task| task.meta.source.source_uid == Some(201))
        .expect("task 201")
        .id;
    let task_202 = tasks
        .iter()
        .find(|task| task.meta.source.source_uid == Some(202))
        .expect("task 202")
        .id;
    let result = import_result(project, tasks, resources, assignments);
    let stored = ok(
        service
            .import_data_durable_with_source(result, Some(source_input()))
            .await,
    );
    assert_eq!(stored.project.revision, 1);

    // A failed durable commit leaves task, revision and retained source/candidate
    // untouched (no partial publish).
    store.fail_next(InjectedFailure::BeforeCommit);
    let failed = service
        .rename_task_preserving_xml_durable(
            project_id,
            task_201,
            "Task 201 renamed".to_string(),
            Some(1),
        )
        .await;
    let failure = storage_message(failed);
    assert!(failure.contains("before commit"), "{failure}");
    assert_eq!(service.get_task(task_201).await.expect("task").name, "Task 201");
    assert_eq!(service.get_project(project_id).await.expect("project").revision, 1);
    let untouched = service
        .authorized_retained_source(project_id, org_id)
        .await
        .expect("source");
    assert_eq!(untouched.decode_bytes().expect("original"), XML_SOURCE.to_vec());
    assert_eq!(untouched.candidate_bytes().expect("candidate"), None);

    let renamed = ok(
        service
            .rename_task_preserving_xml_durable(
                project_id,
                task_201,
                "Task 201 renamed".to_string(),
                Some(1),
            )
            .await,
    );
    assert!(renamed.changed);
    assert_eq!(renamed.revision, 2);
    assert_eq!(renamed.task.name, "Task 201 renamed");
    assert_eq!(renamed.task.meta.source.source_uid, Some(201));
    assert_eq!(renamed.source_revision, 2);
    assert_eq!(renamed.task.id, task_201);
    assert_eq!(service.get_project(project_id).await.expect("project").revision, 2);
    let expected_first = String::from_utf8(XML_SOURCE.to_vec())
        .expect("utf8")
        .replace("<Name>Task 201</Name>", "<Name>Task 201 renamed</Name>");
    let retained = service
        .authorized_retained_source(project_id, org_id)
        .await
        .expect("source");
    assert_eq!(retained.decode_bytes().expect("original"), XML_SOURCE.to_vec());
    assert_eq!(
        retained.candidate_bytes().expect("candidate").expect("present"),
        expected_first.as_bytes().to_vec()
    );

    // A second byte-preserving rename patches the retained candidate, not the
    // immutable original upload.
    let second = ok(
        service
            .rename_task_preserving_xml_durable(
                project_id,
                task_202,
                "Task 202 renamed".to_string(),
                Some(2),
            )
            .await,
    );
    assert_eq!(second.revision, 3);
    let expected_second = expected_first.replace(
        "<Name>Task 202</Name>",
        "<Name>Task 202 renamed</Name>",
    );
    let retained = service
        .authorized_retained_source(project_id, org_id)
        .await
        .expect("source");
    assert_eq!(
        retained.candidate_bytes().expect("candidate").expect("present"),
        expected_second.as_bytes().to_vec()
    );
    assert_eq!(retained.decode_bytes().expect("original"), XML_SOURCE.to_vec());
    assert_eq!(retained.current_source_snapshot().expect("current").revision, 3);

    // Cold reopen restores original and candidate bytes from the snapshot.
    let reopened = ProjectService::with_test_store(store.clone());
    reopened.load_from_db().await;
    let reopened_source = reopened
        .authorized_retained_source(project_id, org_id)
        .await
        .expect("reopened source");
    assert_eq!(reopened_source.decode_bytes().expect("original"), XML_SOURCE.to_vec());
    assert_eq!(
        reopened_source.candidate_bytes().expect("candidate").expect("present"),
        expected_second.as_bytes().to_vec()
    );
    assert_eq!(reopened.get_project(project_id).await.expect("project").revision, 3);
    assert_eq!(
        reopened.get_task(task_202).await.expect("task").name,
        "Task 202 renamed"
    );

    // A non-rename model edit advances the project revision without patching
    // XML, making the candidate stale; the next rename refuses and preserves
    // the previous task/candidate until another explicit path repairs it.
    let mut edited = reopened.get_task(task_201).await.expect("task");
    edited.percent_complete = 40;
    reopened
        .update_task_durable(edited, Some(3))
        .await
        .expect("edit")
        .expect("updated");
    let stale = reopened
        .rename_task_preserving_xml_durable(
            project_id,
            task_201,
            "Task 201 again".to_string(),
            Some(4),
        )
        .await
        .expect_err("stale candidate must be refused");
    match stale {
        ProjectStoreError::TaskXmlRename(TaskXmlRenameRefusal::StaleSource {
            project_revision,
            source_revision,
        }) => {
            assert_eq!(project_revision, 4);
            assert_eq!(source_revision, 3);
        }
        other => panic!("unexpected stale refusal: {other:?}"),
    }
    assert_eq!(reopened.get_task(task_201).await.expect("task").name, "Task 201 renamed");
    assert_eq!(reopened.get_project(project_id).await.expect("project").revision, 4);
    let still = reopened
        .authorized_retained_source(project_id, org_id)
        .await
        .expect("source");
    assert_eq!(
        still.candidate_bytes().expect("candidate").expect("present"),
        expected_second.as_bytes().to_vec()
    );
}
