//! P07/P08 — honest source-kind and regenerated XML copy outcomes after a
//! durable revision apply.
use super::*;
use crate::handlers::export_project::export_project as export_handler;
use crate::handlers::ExportQuery;

use crate::export::export_json;
use crate::import::{ImportFormat, ImportOptions, ImportResult, ProjectImportService};
use crate::retained_source::{canonical_content_type, RetainedSourceInput};
use crate::revision::RevisionDecision;

const BASE_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>P07 Plan</Name>
  <StartDate>2026-09-07T00:00:00</StartDate>
  <MinutesPerDay>480</MinutesPerDay>
  <SourcePlanId>plan-p07</SourcePlanId>
  <Tasks>
    <Task><UID>1</UID><Name>Design</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-07T00:00:00</Start><Finish>2026-09-08T00:00:00</Finish><Duration>PT16H</Duration></Task>
  </Tasks>
</Project>"#;

const REV_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>P07 Plan</Name>
  <StartDate>2026-09-07T00:00:00</StartDate>
  <MinutesPerDay>480</MinutesPerDay>
  <SourcePlanId>plan-p07</SourcePlanId>
  <Tasks>
    <Task><UID>1</UID><Name>Design revised</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-07T00:00:00</Start><Finish>2026-09-08T00:00:00</Finish><Duration>PT16H</Duration></Task>
  </Tasks>
</Project>"#;

fn caller(org: Uuid) -> AuthenticatedUser {
    AuthenticatedUser::new(Uuid::new_v4(), "p08-outcome".into()).with_organization(org)
}

fn import_xml(bytes: &[u8], org: Uuid, owner: Uuid) -> ImportResult {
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

fn source_input(filename: &str, source_kind: &str, bytes: &[u8]) -> RetainedSourceInput {
    RetainedSourceInput {
        source_kind: source_kind.to_string(),
        filename: filename.to_string(),
        content_type: canonical_content_type(source_kind).to_string(),
        bytes: bytes.to_vec(),
    }
}

async fn stored_plan(
    service: &ProjectService,
    org: Uuid,
    owner: Uuid,
) -> (Project, ImportResult) {
    let result = import_xml(BASE_XML.as_bytes(), org, owner);
    let stored = service
        .import_data_durable_with_source(
            result.clone(),
            Some(source_input("base.xml", "ms_project_xml", BASE_XML.as_bytes())),
        )
        .await
        .expect("base plan stored");
    (stored.project, result)
}

fn upload(
    bytes: &[u8],
    filename: &str,
    project_id: Uuid,
    base_revision: Option<u64>,
    approval_token: Option<&str>,
) -> ParsedImport {
    ParsedImport {
        bytes: bytes.to_vec(),
        filename: filename.to_string(),
        explicit_format: None,
        project_id: Some(project_id),
        base_revision,
        decisions: Vec::<RevisionDecision>::new(),
        approval_token: approval_token.map(str::to_string),
        idempotency_key: None,
    }
}

async fn preview_json(
    service: &Arc<ProjectService>,
    user: &AuthenticatedUser,
    upload: ParsedImport,
) -> Result<crate::revision::ImportPreview, ApiError> {
    preview_import_request(service, user, upload)
        .await
        .map(|Json(preview)| preview)
}

async fn compare_result(
    service: &Arc<ProjectService>,
    user: &AuthenticatedUser,
    upload: ParsedImport,
) -> Result<RevisionApplyResult, ApiError> {
    compare_import_request(service, user, upload)
        .await
        .map(|Json(result)| result)
}

async fn export_format(
    service: &Arc<ProjectService>,
    user: &AuthenticatedUser,
    project_id: Uuid,
    format: &str,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let response = export_handler(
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
    .expect("export handler responds");
    let status = response.status();
    let headers = response.headers().clone();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("export body")
        .to_vec();
    (status, headers, body)
}

async fn apply_xml_revision(
    service: &Arc<ProjectService>,
    user: &AuthenticatedUser,
    project_id: Uuid,
    bytes: &[u8],
    filename: &str,
    expected_revision: u64,
) -> RevisionApplyResult {
    let preview = preview_json(
        service,
        user,
        upload(bytes, filename, project_id, Some(expected_revision), None),
    )
    .await
    .expect("preview succeeds");
    assert_eq!(preview.base_revision, Some(expected_revision));
    compare_result(
        service,
        user,
        upload(
            bytes,
            filename,
            project_id,
            Some(expected_revision),
            Some(&preview.approval_token),
        ),
    )
    .await
    .expect("revision applies")
}

#[tokio::test]
async fn xml_and_json_revision_outcomes_report_source_kind_and_xml_copy_honestly() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let user = caller(org);
    let (project, _) = stored_plan(&service, org, user.user_id).await;

    let applied = apply_xml_revision(
        &service,
        &user,
        project.id,
        REV_XML.as_bytes(),
        "revision.xml",
        1,
    )
    .await;
    assert_eq!(applied.revision, 2);

    let (status, headers, body) =
        export_format(&service, &user, project.id, "original").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(body, REV_XML.as_bytes().to_vec());
    assert_eq!(
        headers
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("application/xml")
    );
    assert_eq!(
        headers
            .get("x-gb-export-format")
            .and_then(|value| value.to_str().ok()),
        Some("original-retained-source")
    );
    let disposition = headers
        .get(axum::http::header::CONTENT_DISPOSITION)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    assert!(disposition.contains("filename=\"revision.xml\""), "{disposition}");

    let (status, _, info_body) =
        export_format(&service, &user, project.id, "original-info").await;
    assert_eq!(status, StatusCode::OK);
    let info: serde_json::Value = serde_json::from_slice(&info_body).expect("info JSON");
    assert_eq!(info["available"], serde_json::json!(true));
    assert_eq!(info["source_kind"], serde_json::json!("ms_project_xml"));
    assert_eq!(info["filename"], serde_json::json!("revision.xml"));
    assert_eq!(info["preserved_available"], serde_json::json!(false));
    assert_eq!(
        info["regenerated_fallback_format"],
        serde_json::json!("xml")
    );
    assert_eq!(info["candidate"]["available"], serde_json::json!(false));

    let (status, _, preserved_body) =
        export_format(&service, &user, project.id, "preserved").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let preserved: serde_json::Value =
        serde_json::from_slice(&preserved_body).expect("preserved refusal JSON");
    assert_eq!(
        preserved["code"],
        serde_json::json!("preserved_xml_missing")
    );
    assert_eq!(preserved["fallback_format"], serde_json::json!("xml"));
    assert_eq!(preserved["fallback_is_regenerated"], serde_json::json!(true));

    let (status, headers, xml_body) =
        export_format(&service, &user, project.id, "xml").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("application/xml; charset=utf-8")
    );
    assert_eq!(
        headers
            .get("x-gb-export-format")
            .and_then(|value| value.to_str().ok()),
        Some("ms-project-xml")
    );
    let xml_copy = String::from_utf8(xml_body).expect("XML utf8");
    assert!(xml_copy.contains("<Name>Design revised</Name>"));
    assert!(xml_copy.contains("<SourcePlanId>plan-p07</SourcePlanId>"));
    assert_ne!(xml_copy.as_bytes(), REV_XML.as_bytes());

    // JSON revision retains honest source kind `json`; original download is
    // exact JSON while preserved XML refuses and regenerated XML remains the
    // labelled fallback copy.
    let json_service = Arc::new(ProjectService::new());
    let (json_project, json_base) = stored_plan(&json_service, org, user.user_id).await;
    let mut json_value: serde_json::Value =
        serde_json::from_str(&export_json(&json_base.project, &json_base.tasks))
            .expect("exported JSON parses");
    json_value["tasks"][0]["name"] = serde_json::json!("Design JSON revised");
    let json_bytes = serde_json::to_vec_pretty(&json_value).expect("JSON serializes");
    let json_preview = preview_json(
        &json_service,
        &user,
        upload(&json_bytes, "revision.json", json_project.id, Some(1), None),
    )
    .await
    .expect("JSON revision preview");
    assert_eq!(json_preview.source_kind, "json");
    assert!(json_preview.output_filename.ends_with(".xml"));
    let json_applied = compare_result(
        &json_service,
        &user,
        upload(
            &json_bytes,
            "revision.json",
            json_project.id,
            Some(1),
            Some(&json_preview.approval_token),
        ),
    )
    .await
    .expect("JSON revision applies");
    assert_eq!(json_applied.revision, 2);
    assert_eq!(
        json_applied.project.settings.source_kind.as_deref(),
        Some("json")
    );
    let retained = json_service
        .authorized_retained_source(json_project.id, org)
        .await
        .expect("JSON retained");
    assert_eq!(retained.source_kind, "json");
    assert_eq!(retained.filename, "revision.json");
    assert_eq!(
        retained.content_type,
        "application/json; charset=utf-8"
    );
    assert_eq!(retained.decode_bytes().expect("bytes"), json_bytes);

    let (status, _, original_body) =
        export_format(&json_service, &user, json_project.id, "original").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(original_body, json_bytes);
    let (status, _, refused) =
        export_format(&json_service, &user, json_project.id, "preserved").await;
    assert_eq!(status, StatusCode::CONFLICT);
    let refused_json: serde_json::Value =
        serde_json::from_slice(&refused).expect("preserved refusal JSON");
    assert_eq!(
        refused_json["code"],
        serde_json::json!("byte_preserving_rename_unavailable")
    );
    assert_eq!(
        refused_json["reason"],
        serde_json::json!("unsupported_source_kind")
    );
    assert_eq!(
        refused_json["fallback_format"],
        serde_json::json!("xml")
    );
    let (status, headers, xml_body) =
        export_format(&json_service, &user, json_project.id, "xml").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers
            .get("x-gb-export-format")
            .and_then(|value| value.to_str().ok()),
        Some("ms-project-xml")
    );
    assert!(String::from_utf8(xml_body)
        .expect("XML utf8")
        .contains("<Name>Design JSON revised</Name>"));
}

#[tokio::test]
async fn restored_revision_clears_retained_source_and_keeps_honest_xml_fallback() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let user = caller(org);
    let (project, _) = stored_plan(&service, org, user.user_id).await;
    let applied = apply_xml_revision(
        &service,
        &user,
        project.id,
        REV_XML.as_bytes(),
        "revision.xml",
        1,
    )
    .await;
    let rollback_id = applied.rollback_id.expect("rollback id");
    let (status, _, original) =
        export_format(&service, &user, project.id, "original").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(original, REV_XML.as_bytes().to_vec());

    let Json(restored) = restore_project_revision(
        State(service.clone()),
        Extension(user.clone()),
        Path((project.id, rollback_id)),
        Json(RestoreRollbackRequest {
            base_revision: Some(2),
        }),
    )
    .await
    .expect("restore succeeds with current base revision");
    assert_eq!(restored.revision, 3);
    assert_eq!(restored.rollback_id, None);
    assert_eq!(restored.project.name, "P07 Plan");
    assert_eq!(
        restored.project.settings.source_kind.as_deref(),
        Some("ms_project_xml")
    );
    assert_eq!(
        restored
            .tasks
            .iter()
            .find(|task| task.meta.source.source_uid == Some(1))
            .map(|task| task.name.as_str()),
        Some("Design")
    );

    let (status, _, original_refusal) =
        export_format(&service, &user, project.id, "original").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let refused_json: serde_json::Value =
        serde_json::from_slice(&original_refusal).expect("original refusal JSON");
    assert_eq!(
        refused_json["error"],
        serde_json::json!("original_source_not_retained")
    );

    let (status, _, info_body) =
        export_format(&service, &user, project.id, "original-info").await;
    assert_eq!(status, StatusCode::OK);
    let info: serde_json::Value = serde_json::from_slice(&info_body).expect("info JSON");
    assert_eq!(info["available"], serde_json::json!(false));
    assert_eq!(info["reason"], serde_json::json!("original_source_not_retained"));
    assert_eq!(info["preserved_available"], serde_json::json!(false));
    assert_eq!(
        info["regenerated_fallback_format"],
        serde_json::json!("xml")
    );

    let (status, headers, xml_body) =
        export_format(&service, &user, project.id, "xml").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers
            .get("x-gb-export-format")
            .and_then(|value| value.to_str().ok()),
        Some("ms-project-xml")
    );
    let xml_copy = String::from_utf8(xml_body).expect("XML utf8");
    assert!(xml_copy.contains("<Name>Design</Name>"));
    assert!(!xml_copy.contains("<Name>Design revised</Name>"));

    let (status, Json(body)) = restore_project_revision(
        State(service.clone()),
        Extension(user),
        Path((project.id, rollback_id)),
        Json(RestoreRollbackRequest {
            base_revision: Some(3),
        }),
    )
    .await
    .expect_err("consumed rollback record is not restorable twice");
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert_eq!(body["error"], serde_json::json!("Rollback record not found"));
    assert_eq!(
        service.get_project(project.id).await.expect("project").revision,
        3
    );
}
