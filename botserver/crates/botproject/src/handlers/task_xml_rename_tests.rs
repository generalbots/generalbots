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

#[tokio::test]
async fn xml_rename_route_refuses_unsupported_missing_and_stale_sources_without_mutation() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let user = caller(org);
    let bytes = FIXTURE.as_bytes().to_vec();

    let result = import_fixture(&bytes, org, owner);
    let mpp_task = task_with_uid(&result.tasks, 7);
    let mpp_project = store_with_source(&service, result, "ms_project_mpp", "plan.mpp", b"not xml").await;
    let (status, body) = error_json(
        rename_project_task_preserving_xml(
            State(service.clone()),
            Extension(user.clone()),
            Path((mpp_project.id, mpp_task.id)),
            Json(RenameTaskXmlRequest {
                name: "New".to_string(),
                base_revision: Some(1),
            }),
        )
        .await
        .expect_err("MPP must be refused"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("byte_preserving_rename_unavailable"));
    assert_eq!(body["reason"], serde_json::json!("unsupported_source_kind"));
    assert_eq!(service.get_task(mpp_task.id).await.expect("task").name, "Survey");
    assert_eq!(service.get_project(mpp_project.id).await.expect("project").revision, 1);

    let result = import_fixture(&bytes, org, owner);
    let missing_task = task_with_uid(&result.tasks, 7);
    let missing_project = service
        .import_data_durable(result)
        .await
        .expect("plain import")
        .project;
    let (status, body) = error_json(
        rename_project_task_preserving_xml(
            State(service.clone()),
            Extension(user.clone()),
            Path((missing_project.id, missing_task.id)),
            Json(RenameTaskXmlRequest {
                name: "New".to_string(),
                base_revision: Some(1),
            }),
        )
        .await
        .expect_err("missing source must be refused"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("byte_preserving_rename_unavailable"));
    assert_eq!(body["reason"], serde_json::json!("missing_source"));

    let result = import_fixture(&bytes, org, owner);
    let stale_task = task_with_uid(&result.tasks, 7);
    let stale_project = store_with_source(&service, result, "ms_project_xml", "plan.xml", &bytes).await;
    let mut bumped = service.get_task(stale_task.id).await.expect("task");
    bumped.percent_complete = 10;
    service
        .update_task_durable(bumped, Some(1))
        .await
        .expect("bump")
        .expect("updated");
    let (status, body) = error_json(
        rename_project_task_preserving_xml(
            State(service.clone()),
            Extension(user.clone()),
            Path((stale_project.id, stale_task.id)),
            Json(RenameTaskXmlRequest {
                name: "New".to_string(),
                base_revision: Some(2),
            }),
        )
        .await
        .expect_err("stale retained source must be refused"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("xml_source_stale"));
    assert_eq!(body["reason"], serde_json::json!("stale_source"));
    assert_eq!(body["project_revision"], serde_json::json!(2));
    assert_eq!(body["source_revision"], serde_json::json!(1));
    assert_eq!(service.get_task(stale_task.id).await.expect("task").name, "Survey");
    let retained = service
        .authorized_retained_source(stale_project.id, org)
        .await
        .expect("retained");
    assert_eq!(retained.decode_bytes().expect("original"), bytes);
    assert_eq!(retained.candidate_bytes().expect("candidate"), None);

    // Cross-tenant and base_revision conflicts keep the existing auth/conflict
    // behavior and never mutate the task.
    let result = import_fixture(&bytes, org, owner);
    let guarded_task = task_with_uid(&result.tasks, 7);
    let guarded_project = store_with_source(&service, result, "ms_project_xml", "plan.xml", &bytes).await;
    let other_tenant = caller(Uuid::new_v4());
    let (status, _) = error_json(
        rename_project_task_preserving_xml(
            State(service.clone()),
            Extension(other_tenant),
            Path((guarded_project.id, guarded_task.id)),
            Json(RenameTaskXmlRequest {
                name: "New".to_string(),
                base_revision: Some(1),
            }),
        )
        .await
        .expect_err("cross tenant must be refused"),
    );
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, body) = error_json(
        rename_project_task_preserving_xml(
            State(service.clone()),
            Extension(user.clone()),
            Path((guarded_project.id, guarded_task.id)),
            Json(RenameTaskXmlRequest {
                name: "New".to_string(),
                base_revision: Some(99),
            }),
        )
        .await
        .expect_err("stale base revision must conflict"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("revision_conflict"));
    assert_eq!(service.get_task(guarded_task.id).await.expect("task").name, "Survey");
    assert_eq!(service.get_project(guarded_project.id).await.expect("project").revision, 1);
}

#[tokio::test]
async fn xml_rename_route_refuses_ambiguous_missing_uid_mismatch_and_empty_name() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let user = caller(org);
    let bytes = FIXTURE.as_bytes().to_vec();

    let duplicate_uid_xml = FIXTURE.replace("<UID>1</UID>", "<UID>7</UID>");
    let duplicate_bytes = duplicate_uid_xml.as_bytes().to_vec();
    let result = import_fixture(&duplicate_bytes, org, owner);
    let duplicate_task = task_with_uid(&result.tasks, 7);
    assert_eq!(duplicate_task.name, "Prepare");
    let duplicate_project = store_with_source(
        &service,
        result,
        "ms_project_xml",
        "duplicate.xml",
        &duplicate_bytes,
    )
    .await;
    let (status, body) = error_json(
        rename_project_task_preserving_xml(
            State(service.clone()),
            Extension(user.clone()),
            Path((duplicate_project.id, duplicate_task.id)),
            Json(RenameTaskXmlRequest {
                name: "Renamed".to_string(),
                base_revision: Some(1),
            }),
        )
        .await
        .expect_err("ambiguous task UID must be refused"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("xml_patch_refused"));
    assert_eq!(body["reason"], serde_json::json!("ambiguous_task_uid"));
    assert_eq!(body["task_uid"], serde_json::json!(7));
    assert_eq!(service.get_task(duplicate_task.id).await.expect("task").name, "Prepare");

    let result = import_fixture(&bytes, org, owner);
    let mut local_task = task_with_uid(&result.tasks, 7);
    local_task.id = Uuid::new_v4();
    local_task.meta.source.source_uid = None;
    local_task.name = "Local task".to_string();
    let mut local_result = result;
    local_result.tasks.push(local_task.clone());
    let local_project = store_with_source(
        &service,
        local_result,
        "ms_project_xml",
        "local.xml",
        &bytes,
    )
    .await;
    let (status, body) = error_json(
        rename_project_task_preserving_xml(
            State(service.clone()),
            Extension(user.clone()),
            Path((local_project.id, local_task.id)),
            Json(RenameTaskXmlRequest {
                name: "Renamed".to_string(),
                base_revision: Some(1),
            }),
        )
        .await
        .expect_err("missing source UID must be refused"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("byte_preserving_rename_unavailable"));
    assert_eq!(body["reason"], serde_json::json!("missing_task_source_uid"));

    let result = import_fixture(&bytes, org, owner);
    let mut mismatch_task = task_with_uid(&result.tasks, 7);
    mismatch_task.name = "Survey old".to_string();
    let mismatch_id = mismatch_task.id;
    let mut mismatch_result = result;
    for task in mismatch_result.tasks.iter_mut() {
        if task.id == mismatch_id {
            task.name = "Survey old".to_string();
        }
    }
    let mismatch_project = store_with_source(
        &service,
        mismatch_result,
        "ms_project_xml",
        "mismatch.xml",
        &bytes,
    )
    .await;
    let (status, body) = error_json(
        rename_project_task_preserving_xml(
            State(service.clone()),
            Extension(user.clone()),
            Path((mismatch_project.id, mismatch_id)),
            Json(RenameTaskXmlRequest {
                name: "Renamed".to_string(),
                base_revision: Some(1),
            }),
        )
        .await
        .expect_err("current name mismatch must be refused"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("xml_patch_refused"));
    assert_eq!(body["reason"], serde_json::json!("current_name_mismatch"));
    assert_eq!(body["expected_name"], serde_json::json!("Survey old"));
    assert_eq!(body["found_name"], serde_json::json!("Survey"));
    assert_eq!(service.get_task(mismatch_id).await.expect("task").name, "Survey old");
    assert_eq!(
        service
            .authorized_retained_source(mismatch_project.id, org)
            .await
            .expect("retained")
            .candidate_bytes()
            .expect("candidate"),
        None
    );

    let result = import_fixture(&bytes, org, owner);
    let empty_task = task_with_uid(&result.tasks, 7);
    let empty_project = store_with_source(&service, result, "ms_project_xml", "empty.xml", &bytes).await;
    let (status, body) = error_json(
        rename_project_task_preserving_xml(
            State(service.clone()),
            Extension(user),
            Path((empty_project.id, empty_task.id)),
            Json(RenameTaskXmlRequest {
                name: "   ".to_string(),
                base_revision: Some(1),
            }),
        )
        .await
        .expect_err("empty name must be refused"),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], serde_json::json!("task_name_required"));
    assert_eq!(service.get_task(empty_task.id).await.expect("task").name, "Survey");
}

#[test]
fn capability_manifest_documents_byte_preserving_rename_and_preserved_download() {
    let caps = crate::export::mpp::capabilities_json();
    assert_eq!(caps["export"]["preserved"]["byte_preserving"], serde_json::json!(true));
    assert_eq!(
        caps["export"]["preserved"]["available"],
        serde_json::json!("when_preserved_candidate_matches_revision")
    );
    assert_eq!(
        caps["export"]["preserved"]["regenerated_fallback_format"],
        serde_json::json!("xml")
    );
    let rename = &caps["source_retention"]["byte_preserving_task_rename"];
    assert_eq!(
        rename["route"],
        serde_json::json!("/api/projects/{project_id}/tasks/{task_id}/rename-xml")
    );
    assert_eq!(rename["method"], serde_json::json!("PUT"));
    assert_eq!(
        rename["preserved_download_format"],
        serde_json::json!("preserved")
    );
    assert_eq!(rename["regenerated_fallback_format"], serde_json::json!("xml"));
    let refuses = rename["refuses"]
        .as_array()
        .map(|values| values.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>())
        .unwrap_or_default();
    for expected in [
        "mpp_or_non_xml",
        "missing_source",
        "stale_source",
        "missing_task_source_uid",
        "ambiguous_task_uid",
        "ambiguous_name_node",
        "current_name_mismatch",
    ] {
        assert!(refuses.contains(&expected), "manifest must disclose {expected}");
    }
}
