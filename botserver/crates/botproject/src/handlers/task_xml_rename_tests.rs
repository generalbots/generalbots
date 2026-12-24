//! P03 — authorized HTTP route for byte-preserving single Project XML
//! Task/Name rename, preserved download and explicit refusal cases.
use super::*;

use crate::import::{ImportFormat, ImportOptions, ProjectImportService};
use crate::retained_source::{canonical_content_type, RetainedSourceInput};

const FIXTURE: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<!-- P03 preserved source comment -->
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Patch fixture</Name>
  <StartDate>2026-09-07T09:00:00</StartDate>
  <FinishDate>2026-09-09T18:00:00</FinishDate>
  <MinutesPerDay>480</MinutesPerDay>
  <CalendarUID>1</CalendarUID>
  <CustomData keep="verbatim">unknown field stays</CustomData>
  <Tasks>
    <Task>
      <UID>1</UID>
      <Name>Prepare</Name>
      <WBS>1</WBS>
      <OutlineLevel>1</OutlineLevel>
      <Start>2026-09-07T09:00:00</Start>
      <Finish>2026-09-07T18:00:00</Finish>
      <Duration>PT8H</Duration>
      <ExtendedAttribute><FieldID>188743731</FieldID><Value>Custom</Value></ExtendedAttribute>
    </Task>
    <Task>
      <UID>7</UID>
      <Name>Survey</Name>
      <WBS>2</WBS>
      <OutlineLevel>1</OutlineLevel>
      <Start>2026-09-09T09:00:00</Start>
      <Finish>2026-09-09T18:00:00</Finish>
      <Duration>PT8H</Duration>
      <PredecessorLink><PredecessorUID>1</PredecessorUID><Type>1</Type><LinkLag>0</LinkLag></PredecessorLink>
    </Task>
  </Tasks>
  <Resources>
    <Resource><UID>7</UID><Name>Crew</Name><Type>1</Type><MaxUnits>1</MaxUnits></Resource>
  </Resources>
  <Assignments>
    <Assignment><UID>1</UID><TaskUID>7</TaskUID><ResourceUID>7</ResourceUID><Units>0.5</Units></Assignment>
  </Assignments>
</Project>"#;

fn caller(org: Uuid) -> AuthenticatedUser {
    AuthenticatedUser::new(Uuid::new_v4(), "p03-name".into()).with_organization(org)
}

fn import_fixture(bytes: &[u8], org: Uuid, owner: Uuid) -> crate::import::ImportResult {
    ProjectImportService::new()
        .import(
            bytes,
            ImportOptions {
                format: ImportFormat::MsProjectXml,
                organization_id: org,
                owner_id: owner,
                ..ImportOptions::default()
            },
        )
        .expect("fixture imports")
}

async fn store_with_source(
    service: &ProjectService,
    result: crate::import::ImportResult,
    source_kind: &str,
    filename: &str,
    bytes: &[u8],
) -> Project {
    let source = RetainedSourceInput {
        source_kind: source_kind.to_string(),
        filename: filename.to_string(),
        content_type: canonical_content_type(source_kind).to_string(),
        bytes: bytes.to_vec(),
    };
    service
        .import_data_durable_with_source(result, Some(source))
        .await
        .expect("import with retained source")
        .project
}

fn task_with_uid(tasks: &[ProjectTask], uid: i64) -> ProjectTask {
    tasks
        .iter()
        .find(|task| task.meta.source.source_uid == Some(uid))
        .cloned()
        .expect("fixture task UID")
}

async fn export_bytes(
    service: &Arc<ProjectService>,
    user: &AuthenticatedUser,
    project_id: Uuid,
    format: &str,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let response = export_project(
        State(service.clone()),
        Extension(user.clone()),
        Path(project_id),
        Query(ExportQuery {
            format: Some(format.to_string()),
            slot: None,
            baseline: None,
            acknowledge_loss: None,
            save_mode: None,
            source_present: None,
        }),
    )
    .await
    .expect("export response");
    let status = response.status();
    let headers = response.headers().clone();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("export body")
        .to_vec();
    (status, headers, body)
}

fn error_json(error: ApiError) -> (StatusCode, serde_json::Value) {
    let (status, Json(body)) = error;
    (status, body)
}

#[tokio::test]
async fn xml_rename_route_preserves_every_other_byte_and_exports_honest_views() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let user = caller(org);
    let original = FIXTURE.as_bytes().to_vec();
    let result = import_fixture(&original, org, owner);
    let task = task_with_uid(&result.tasks, 7);
    let project = store_with_source(&service, result, "ms_project_xml", "plan.xml", &original).await;

    let before_preserved = export_project(
        State(service.clone()),
        Extension(user.clone()),
        Path(project.id),
        Query(ExportQuery {
            format: Some("preserved".to_string()),
            slot: None,
            baseline: None,
            acknowledge_loss: None,
            save_mode: None,
            source_present: None,
        }),
    )
    .await
    .expect("no candidate response");
    assert_eq!(before_preserved.status(), StatusCode::NOT_FOUND);
    let before_body = axum::body::to_bytes(before_preserved.into_body(), usize::MAX)
        .await
        .expect("body");
    let before_json: serde_json::Value = serde_json::from_slice(&before_body).expect("json");
    assert_eq!(before_json["code"], serde_json::json!("preserved_xml_missing"));
    assert_eq!(before_json["fallback_format"], serde_json::json!("xml"));
    assert_eq!(before_json["fallback_is_regenerated"], serde_json::json!(true));

    let Json(outcome) = rename_project_task_preserving_xml(
        State(service.clone()),
        Extension(user.clone()),
        Path((project.id, task.id)),
        Json(RenameTaskXmlRequest {
            name: "Survey & estimate".to_string(),
            base_revision: Some(1),
        }),
    )
    .await
    .expect("authorized rename succeeds");
    assert!(outcome.changed);
    assert_eq!(outcome.revision, 2);
    assert_eq!(outcome.task.name, "Survey & estimate");
    assert_eq!(outcome.escaped_name, "Survey &amp; estimate");
    assert_eq!(outcome.source_revision, 2);
    assert_eq!(outcome.preserved_download_format, "preserved");
    assert!(outcome.original_upload_preserved);
    assert!(outcome.preserved_download_route.contains("format=preserved"));

    let project_after = service.get_project(project.id).await.expect("project");
    assert_eq!(project_after.revision, 2);
    let stored_task = service.get_task(task.id).await.expect("task");
    assert_eq!(stored_task.name, "Survey & estimate");

    let retained = service
        .authorized_retained_source(project.id, org)
        .await
        .expect("retained source");
    assert_eq!(
        retained.decode_bytes().expect("original bytes"),
        original,
        "the exact uploaded original remains immutable"
    );
    let expected = FIXTURE.replace(
        "<Name>Survey</Name>",
        "<Name>Survey &amp; estimate</Name>",
    );
    assert_eq!(
        retained.candidate_bytes().expect("candidate").expect("present"),
        expected.as_bytes().to_vec(),
        "only the one Task/Name span changes"
    );
    assert_eq!(
        retained.current_source_snapshot().expect("current").revision,
        2
    );

    let (status, headers, body) =
        export_bytes(&service, &user, project.id, "original").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, original, "format=original stays the uploaded bytes");
    assert_eq!(
        headers
            .get("x-gb-export-format")
            .and_then(|value| value.to_str().ok()),
        Some("original-retained-source")
    );

    let (status, headers, body) =
        export_bytes(&service, &user, project.id, "preserved").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, expected.as_bytes().to_vec());
    assert_eq!(
        headers
            .get("x-gb-export-format")
            .and_then(|value| value.to_str().ok()),
        Some("ms-project-xml-preserved")
    );
    assert_eq!(
        headers
            .get(axum::http::header::CONTENT_DISPOSITION)
            .and_then(|value| value.to_str().ok())
            .unwrap_or(""),
        "attachment; filename=\"plan.xml\""
    );

    // A no-op rename returns the current candidate without bumping revision.
    let Json(noop) = rename_project_task_preserving_xml(
        State(service.clone()),
        Extension(user.clone()),
        Path((project.id, task.id)),
        Json(RenameTaskXmlRequest {
            name: "Survey & estimate".to_string(),
            base_revision: Some(2),
        }),
    )
    .await
    .expect("no-op rename");
    assert!(!noop.changed);
    assert_eq!(noop.revision, 2);
    assert_eq!(
        service.get_project(project.id).await.expect("project").revision,
        2
    );

    // A later non-rename edit makes the preserved candidate stale: the
    // preserved download refuses, while the explicitly regenerated XML still
    // works as a safe fallback.
    let mut edited = service.get_task(task.id).await.expect("task");
    edited.percent_complete = 25;
    let updated = service
        .update_task_durable(edited, Some(2))
        .await
        .expect("edit")
        .expect("updated task");
    assert_eq!(updated.percent_complete, 25);
    assert_eq!(
        service.get_project(project.id).await.expect("project").revision,
        3
    );
    let (status, _, stale_body) =
        export_bytes(&service, &user, project.id, "preserved").await;
    assert_eq!(status, StatusCode::CONFLICT);
    let stale_json: serde_json::Value = serde_json::from_slice(&stale_body).expect("json");
    assert_eq!(stale_json["code"], serde_json::json!("xml_source_stale"));
    assert_eq!(stale_json["project_revision"], serde_json::json!(3));
    assert_eq!(stale_json["source_revision"], serde_json::json!(2));
    assert_eq!(stale_json["fallback_is_regenerated"], serde_json::json!(true));
    let (status, headers, _) = export_bytes(&service, &user, project.id, "xml").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers
            .get("x-gb-export-format")
            .and_then(|value| value.to_str().ok()),
        Some("ms-project-xml")
    );
}

#[path = "task_xml_rename_refusal_tests.rs"]
mod refusal_tests;
