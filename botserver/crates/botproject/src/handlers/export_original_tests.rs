//! P01/P08 — original retained source route, exact filename/disposition,
//! tenant authorization, no-retained refusal, corruption refusal and manifest.
use super::*;

use crate::import::{ImportFormat, ImportOptions, ProjectImportService};
use crate::retained_source::{canonical_content_type, RetainedSourceInput};

const ORIGINAL_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Retained Project</Name>
  <MinutesPerDay>480</MinutesPerDay>
  <Tasks>
    <Task><UID>1</UID><Name>Task</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-01T00:00:00</Start><Finish>2026-09-01T00:00:00</Finish><Duration>PT8H</Duration></Task>
  </Tasks>
</Project>"#;

fn caller(org: Uuid) -> AuthenticatedUser {
    AuthenticatedUser::new(Uuid::new_v4(), "original-tester".into()).with_organization(org)
}

fn query(format: &str) -> ExportQuery {
    ExportQuery {
        format: Some(format.to_string()),
        slot: None,
        baseline: None,
        acknowledge_loss: None,
        save_mode: None,
        source_present: None,
    }
}

fn import_result(org: Uuid, owner: Uuid, name: &str) -> crate::import::ImportResult {
    let xml = ORIGINAL_XML.replace("Retained Project", name);
    ProjectImportService::new()
        .import(
            xml.as_bytes(),
            ImportOptions {
                format: ImportFormat::MsProjectXml,
                organization_id: org,
                owner_id: owner,
                ..ImportOptions::default()
            },
        )
        .expect("fixture imports")
}

async fn stored_project_with_original(
    service: &ProjectService,
    org: Uuid,
    owner: Uuid,
    filename: &str,
) -> (Project, Vec<u8>) {
    let result = import_result(org, owner, "Retained Project");
    let bytes = ORIGINAL_XML.as_bytes().to_vec();
    let source = RetainedSourceInput {
        source_kind: "ms_project_xml".to_string(),
        filename: filename.to_string(),
        content_type: canonical_content_type("ms_project_xml").to_string(),
        bytes: bytes.clone(),
    };
    let stored = service
        .import_data_durable_with_source(result, Some(source))
        .await
        .expect("import with retained source");
    (stored.project, bytes)
}

#[tokio::test]
async fn original_download_returns_exact_bytes_and_exact_filename_disposition() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let user = caller(org);
    let (project, bytes) =
        stored_project_with_original(&service, org, owner, "Contractor Plan.xml").await;

    let response = export_project(
        State(service.clone()),
        Extension(user.clone()),
        Path(project.id),
        Query(query("original")),
    )
    .await
    .expect("original download response");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("application/xml")
    );
    assert_eq!(
        response
            .headers()
            .get("x-gb-export-format")
            .and_then(|value| value.to_str().ok()),
        Some("original-retained-source")
    );
    let disposition = response
        .headers()
        .get(axum::http::header::CONTENT_DISPOSITION)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    assert!(
        disposition.contains("filename=\"Contractor Plan.xml\""),
        "exact server filename is used: {disposition}"
    );
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("response body");
    assert_eq!(body.as_ref(), bytes.as_slice());

    let info_response = export_project(
        State(service.clone()),
        Extension(user.clone()),
        Path(project.id),
        Query(query("original-info")),
    )
    .await
    .expect("original info response");
    assert_eq!(info_response.status(), StatusCode::OK);
    let info_body = axum::body::to_bytes(info_response.into_body(), usize::MAX)
        .await
        .expect("info body");
    let info: serde_json::Value =
        serde_json::from_slice(&info_body).expect("info JSON");
    assert_eq!(info["available"], serde_json::json!(true));
    assert_eq!(info["filename"], serde_json::json!("Contractor Plan.xml"));
    assert_eq!(info["revision"], serde_json::json!(1));
    assert_eq!(info["source_kind"], serde_json::json!("ms_project_xml"));
    assert_eq!(info["byte_len"], serde_json::json!(bytes.len()));
    assert!(info.get("bytes_base64").is_none());
}

#[tokio::test]
async fn original_download_is_tenant_scoped_and_refuses_absent_or_corrupt_bytes() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let user = caller(org);
    let (project, _) =
        stored_project_with_original(&service, org, owner, "source.xml").await;

    let other_tenant = caller(Uuid::new_v4());
    let denied = export_project(
        State(service.clone()),
        Extension(other_tenant.clone()),
        Path(project.id),
        Query(query("original")),
    )
    .await
    .err()
    .expect("cross-tenant original download must be refused");
    assert_eq!(denied.0, StatusCode::FORBIDDEN);
    let denied_info = export_project(
        State(service.clone()),
        Extension(other_tenant),
        Path(project.id),
        Query(query("original-info")),
    )
    .await
    .err()
    .expect("cross-tenant original info must be refused");
    assert_eq!(denied_info.0, StatusCode::FORBIDDEN);

    let plain_result = import_result(org, owner, "No retained source");
    let plain = service
        .import_data_durable(plain_result)
        .await
        .expect("plain import");
    let missing = export_project(
        State(service.clone()),
        Extension(user.clone()),
        Path(plain.project.id),
        Query(query("original")),
    )
    .await
    .expect("missing original returns explicit refusal response");
    assert_eq!(missing.status(), StatusCode::NOT_FOUND);
    let missing_body = axum::body::to_bytes(missing.into_body(), usize::MAX)
        .await
        .expect("missing body");
    let missing_json: serde_json::Value =
        serde_json::from_slice(&missing_body).expect("missing JSON");
    assert_eq!(
        missing_json["error"],
        serde_json::json!("original_source_not_retained")
    );
    let missing_info = export_project(
        State(service.clone()),
        Extension(user.clone()),
        Path(plain.project.id),
        Query(query("original-info")),
    )
    .await
    .expect("missing info");
    let missing_info_body = axum::body::to_bytes(missing_info.into_body(), usize::MAX)
        .await
        .expect("missing info body");
    let missing_info_json: serde_json::Value =
        serde_json::from_slice(&missing_info_body).expect("missing info JSON");
    assert_eq!(missing_info_json["available"], serde_json::json!(false));
    assert_eq!(
        missing_info_json["reason"],
        serde_json::json!("original_source_not_retained")
    );
    assert_eq!(
        missing_info_json["preserved_available"],
        serde_json::json!(false)
    );
    assert_eq!(
        missing_info_json["preserved_download_format"],
        serde_json::json!("preserved")
    );
    assert_eq!(
        missing_info_json["regenerated_fallback_format"],
        serde_json::json!("xml")
    );

    let mut snapshot = service
        .export_snapshot_json(org)
        .await
        .expect("snapshot");
    snapshot["retained_sources"][0]["checksum"] = serde_json::json!("0000000000000000");
    let corrupted_service = Arc::new(ProjectService::new());
    corrupted_service
        .load_snapshot_json(snapshot)
        .await
        .expect("corrupt snapshot loads as untrusted metadata");
    let corrupt = export_project(
        State(corrupted_service.clone()),
        Extension(user.clone()),
        Path(project.id),
        Query(query("original")),
    )
    .await
    .expect("corrupt original returns refusal response");
    assert_eq!(corrupt.status(), StatusCode::CONFLICT);
    let corrupt_body = axum::body::to_bytes(corrupt.into_body(), usize::MAX)
        .await
        .expect("corrupt body");
    let corrupt_json: serde_json::Value =
        serde_json::from_slice(&corrupt_body).expect("corrupt JSON");
    assert_eq!(
        corrupt_json["error"],
        serde_json::json!("retained_source_corrupt")
    );

    let corrupt_info = export_project(
        State(corrupted_service.clone()),
        Extension(user),
        Path(project.id),
        Query(query("original-info")),
    )
    .await
    .expect("corrupt info response");
    assert_eq!(corrupt_info.status(), StatusCode::OK);
    let corrupt_info_body = axum::body::to_bytes(corrupt_info.into_body(), usize::MAX)
        .await
        .expect("corrupt info body");
    let corrupt_info_json: serde_json::Value =
        serde_json::from_slice(&corrupt_info_body).expect("corrupt info JSON");
    assert_eq!(corrupt_info_json["available"], serde_json::json!(false));
    assert_eq!(
        corrupt_info_json["reason"],
        serde_json::json!("retained_source_corrupt")
    );
    assert_eq!(
        corrupt_info_json["preserved_available"],
        serde_json::json!(false)
    );
    assert_eq!(
        corrupt_info_json["preserved_download_format"],
        serde_json::json!("preserved")
    );
    assert_eq!(
        corrupt_info_json["regenerated_fallback_format"],
        serde_json::json!("xml")
    );
}

#[test]
fn capability_manifest_describes_original_retention_honestly() {
    let caps = crate::export::mpp::capabilities_json();
    assert_eq!(caps["export"]["original"]["read"], serde_json::json!(true));
    assert_eq!(caps["export"]["original"]["write"], serde_json::json!(false));
    assert_eq!(
        caps["export"]["original"]["download"],
        serde_json::json!(true)
    );
    assert_eq!(
        caps["export"]["original"]["retained_source_required"],
        serde_json::json!(true)
    );
    assert_eq!(
        caps["export"]["original"]["available"],
        serde_json::json!("when_retained")
    );
    assert!(caps["export"]["original"]["route"]
        .as_str()
        .map(|route| route.contains("format=original"))
        .unwrap_or(false));
    assert_eq!(
        caps["export"]["original"]["write_verified"],
        serde_json::json!(false)
    );
    assert_eq!(caps["export"]["mpp"]["write"], serde_json::json!(false));
    assert_eq!(
        caps["source_retention"]["retained_on_import"],
        serde_json::json!(true)
    );
    let bound = caps["source_retention"]["bound_to"]
        .as_array()
        .map(|values| values.iter().filter_map(|v| v.as_str()).collect::<Vec<_>>())
        .unwrap_or_default();
    assert_eq!(bound, vec!["project_id", "organization_id", "revision"]);
}
