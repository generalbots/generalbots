//! P08 — route-level tenant authorization and honest response/filename
//! contracts for generated export formats, native MPP refusal and capabilities.
use super::*;

use crate::import::{ImportFormat, ImportOptions, ProjectImportService};

const XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Export Routes</Name>
  <StartDate>2026-09-01T08:00:00</StartDate>
  <MinutesPerDay>480</MinutesPerDay>
  <Tasks>
    <Task><UID>1</UID><Name>Build</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-01T08:00:00</Start><Finish>2026-09-01T17:00:00</Finish><Duration>PT8H</Duration></Task>
  </Tasks>
</Project>"#;

fn caller(org: Uuid) -> AuthenticatedUser {
    AuthenticatedUser::new(Uuid::new_v4(), "p08-routes".into()).with_organization(org)
}

fn query(format: &str, save_mode: Option<&str>) -> ExportQuery {
    ExportQuery {
        format: Some(format.to_string()),
        slot: None,
        baseline: None,
        acknowledge_loss: None,
        save_mode: save_mode.map(str::to_string),
        source_present: None,
    }
}

async fn stored_project(service: &ProjectService, org: Uuid, owner: Uuid) -> Project {
    let imported = ProjectImportService::new()
        .import(
            XML.as_bytes(),
            ImportOptions {
                format: ImportFormat::MsProjectXml,
                organization_id: org,
                owner_id: owner,
                ..ImportOptions::default()
            },
        )
        .expect("fixture imports");
    service
        .import_data_durable(imported)
        .await
        .expect("fixture stored")
        .project
}

async fn response_parts(
    service: &Arc<ProjectService>,
    user: &AuthenticatedUser,
    project_id: Uuid,
    query: ExportQuery,
) -> (StatusCode, axum::http::HeaderMap, axum::body::Bytes) {
    let response = export_project(
        State(service.clone()),
        Extension(user.clone()),
        Path(project_id),
        Query(query),
    )
    .await
    .expect("export handler responds");
    let status = response.status();
    let headers = response.headers().clone();
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("export body");
    (status, headers, body)
}

fn header(headers: &axum::http::HeaderMap, name: &str) -> String {
    headers
        .get(name)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("")
        .to_string()
}

#[tokio::test]
async fn generated_exports_are_tenant_scoped_and_label_formats_honestly() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let user = caller(org);
    let project = stored_project(&service, org, owner).await;

    let intruder = caller(Uuid::new_v4());
    for format in ["xml", "json", "csv", "capabilities", "mpp", "mpp-legacy-xml"] {
        let denied = export_project(
            State(service.clone()),
            Extension(intruder.clone()),
            Path(project.id),
            Query(query(format, None)),
        )
        .await
        .err()
        .expect("cross-tenant export must fail");
        assert_eq!(denied.0, StatusCode::FORBIDDEN, "cross-tenant {format}");
    }
    let missing_id = Uuid::new_v4();
    for format in ["xml", "json", "capabilities"] {
        let missing = export_project(
            State(service.clone()),
            Extension(user.clone()),
            Path(missing_id),
            Query(query(format, None)),
        )
        .await
        .err()
        .expect("missing project export must fail");
        assert_eq!(missing.0, StatusCode::NOT_FOUND, "missing project {format}");
    }

    let (status, headers, body) =
        response_parts(&service, &user, project.id, query("xml", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "x-gb-export-format"), "ms-project-xml");
    assert!(header(&headers, "content-disposition").ends_with(".xml\""));
    assert!(String::from_utf8_lossy(&body).contains("<Project"));

    let (status, headers, body) =
        response_parts(&service, &user, project.id, query("mpp-legacy-xml", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "x-gb-export-format"), "ms-project-xml-legacy-v1");
    assert!(header(&headers, "content-disposition").ends_with(".xml\""));
    assert!(!header(&headers, "content-disposition").contains(".mpp"));
    assert!(String::from_utf8_lossy(&body).contains("<Project"));

    let (status, headers, body) =
        response_parts(&service, &user, project.id, query("json", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(header(&headers, "content-type").starts_with("application/json"));
    assert!(header(&headers, "content-disposition").ends_with(".json\""));
    let parsed: serde_json::Value = serde_json::from_slice(&body).expect("json body");
    assert_eq!(parsed["name"], serde_json::json!("Export Routes"));

    let (status, headers, body) =
        response_parts(&service, &user, project.id, query("csv", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert!(header(&headers, "content-type").starts_with("text/csv"));
    assert!(header(&headers, "content-disposition").ends_with(".csv\""));
    assert!(String::from_utf8_lossy(&body).starts_with("name,start,end,duration,progress"));

    let (status, headers, body) =
        response_parts(&service, &user, project.id, query("mpp", None)).await;
    assert_eq!(status, StatusCode::NOT_IMPLEMENTED);
    assert!(headers.get(axum::http::header::CONTENT_DISPOSITION).is_none());
    assert!(headers.get("x-gb-export-format").is_none());
    let refusal: serde_json::Value = serde_json::from_slice(&body).expect("mpp refusal");
    assert_eq!(refusal["error"], serde_json::json!("unsupported_format"));
    assert_eq!(refusal["format"], serde_json::json!("mpp"));
    assert_eq!(refusal["write_supported"], serde_json::json!(false));
    assert_eq!(refusal["source_bytes_preserved"], serde_json::json!(false));
    let refusal_text = String::from_utf8_lossy(&body);
    assert!(!refusal_text.contains("<Project"));
    assert!(!refusal_text.contains(".mpp\""));

    let (status, headers, body) =
        response_parts(&service, &user, project.id, query("mpp", Some("overwrite"))).await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(headers.get(axum::http::header::CONTENT_DISPOSITION).is_none());
    let overwrite: serde_json::Value = serde_json::from_slice(&body).expect("overwrite refusal");
    assert_eq!(
        overwrite["error"],
        serde_json::json!("destructive_overwrite_refused")
    );
    assert_eq!(overwrite["save_mode"], serde_json::json!("overwrite"));
    assert_eq!(overwrite["source_bytes_preserved"], serde_json::json!(false));

    let (status, _, preflight_body) =
        response_parts(&service, &user, project.id, query("mpp-preflight", None)).await;
    assert_eq!(status, StatusCode::OK);
    let preflight: serde_json::Value =
        serde_json::from_slice(&preflight_body).expect("preflight");
    assert_eq!(preflight["source_present"], serde_json::json!(false));
    assert_eq!(preflight["source_bytes_preserved"], serde_json::json!(false));
    assert_eq!(preflight["native_write_available"], serde_json::json!(false));

    let (status, _, body) =
        response_parts(&service, &user, project.id, query("capabilities", None)).await;
    assert_eq!(status, StatusCode::OK);
    let caps: serde_json::Value = serde_json::from_slice(&body).expect("capabilities");
    assert_eq!(caps["import"]["mpp"]["read"], serde_json::json!(true));
    assert_eq!(caps["export"]["mpp"]["write"], serde_json::json!(false));
    assert_eq!(caps["writer"]["verified"], serde_json::json!(false));
    assert_eq!(caps["export"]["original"]["download"], serde_json::json!(true));
    assert_eq!(caps["export"]["preserved"]["byte_preserving"], serde_json::json!(true));
    let wording = caps["agent_wording"].as_str().expect("agent wording");
    assert!(wording.contains("editable internal project plan"));
    assert!(wording.contains("Native Microsoft Project (.mpp) write is disabled"));
    assert!(wording.contains("no edited .mpp file was saved"));
    assert!(wording.contains("Project XML (.xml) copy"));
    assert!(wording.contains("regenerated Project XML copy"));

    let unknown = export_project(
        State(service.clone()),
        Extension(user),
        Path(project.id),
        Query(query("unknown-format", None)),
    )
    .await
    .err()
    .expect("unknown format must be refused");
    assert_eq!(unknown.0, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn unsupported_native_and_legacy_format_contracts_never_silently_fallback() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let user = caller(org);
    let project = stored_project(&service, org, owner).await;

    // Native save mode is validated before any refusal/write decision.
    let invalid_mode = export_project(
        State(service.clone()),
        Extension(user.clone()),
        Path(project.id),
        Query(query("mpp", Some("replace"))),
    )
    .await
    .err()
    .expect("unsupported save_mode must be refused");
    assert_eq!(invalid_mode.0, StatusCode::BAD_REQUEST);
    let (_, Json(invalid_body)) = invalid_mode;
    let invalid_message = invalid_body["error"].as_str().unwrap_or("");
    assert!(invalid_message.contains("save_mode"), "{invalid_message}");

    // Saving a copy is the default and explicitly selecting copy still returns
    // the typed unsupported_format contract with XML action and no download.
    for mode in [None, Some("copy")] {
        let (status, headers, body) =
            response_parts(&service, &user, project.id, query("mpp", mode)).await;
        assert_eq!(status, StatusCode::NOT_IMPLEMENTED);
        assert!(headers.get(axum::http::header::CONTENT_DISPOSITION).is_none());
        assert!(headers.get("x-gb-export-format").is_none());
        let refusal: serde_json::Value = serde_json::from_slice(&body).expect("mpp refusal");
        assert_eq!(refusal["error"], serde_json::json!("unsupported_format"));
        assert_eq!(refusal["format"], serde_json::json!("mpp"));
        assert_eq!(refusal["save_mode"], serde_json::json!(mode.unwrap_or("copy")));
        assert_eq!(refusal["read_supported"], serde_json::json!(true));
        assert_eq!(refusal["write_supported"], serde_json::json!(false));
        assert!(refusal["preflight"].is_object());
        let actions = refusal["actions"].as_array().expect("actions");
        assert!(actions
            .iter()
            .any(|action| action["action"] == "export_xml"
                && action["format"] == "xml"
                && action["destructive"] == false));
        assert!(actions.iter().any(|action| action["action"] == "cancel"));
    }

    // Format matching is case-insensitive but never aliases native MPP to XML.
    let (status, _, body) = response_parts(
        &service,
        &user,
        project.id,
        query("MPP", Some("copy")),
    )
    .await;
    assert_eq!(status, StatusCode::NOT_IMPLEMENTED);
    let upper: serde_json::Value = serde_json::from_slice(&body).expect("upper mpp refusal");
    assert_eq!(upper["error"], serde_json::json!("unsupported_format"));

    // The versioned legacy alias returns real XML with XML filename/header.
    let (status, headers, body) =
        response_parts(&service, &user, project.id, query("mpp_xml_v1", None)).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(header(&headers, "x-gb-export-format"), "ms-project-xml-legacy-v1");
    assert!(header(&headers, "content-disposition").ends_with(".xml\""));
    assert!(!header(&headers, "content-disposition").contains(".mpp"));
    let legacy = String::from_utf8_lossy(&body);
    assert!(legacy.starts_with("<?xml"));
    assert!(legacy.contains("<Project"));

    // Unknown format names are refused with the truthful supported list.
    let unknown = export_project(
        State(service.clone()),
        Extension(user.clone()),
        Path(project.id),
        Query(query("mpp-candidate", None)),
    )
    .await
    .err()
    .expect("unknown format must be refused");
    assert_eq!(unknown.0, StatusCode::BAD_REQUEST);
    let (_, Json(unknown_body)) = unknown;
    let unknown_message = unknown_body["error"].as_str().unwrap_or("");
    for expected in [
        "Unsupported export format",
        "original",
        "preserved",
        "mpp-preflight",
        "mpp-legacy-xml",
        "verified writer",
    ] {
        assert!(
            unknown_message.contains(expected),
            "unknown format refusal should name {expected}: {unknown_message}"
        );
    }

    // Original source that was never retained is an explicit 404 contract,
    // never a silent fallback to regenerated XML.
    let (status, _, original_body) =
        response_parts(&service, &user, project.id, query("original", None)).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let original: serde_json::Value =
        serde_json::from_slice(&original_body).expect("original refusal");
    assert_eq!(original["error"], serde_json::json!("original_source_not_retained"));
    assert_eq!(original["retained_source_available"], serde_json::json!(false));
}
