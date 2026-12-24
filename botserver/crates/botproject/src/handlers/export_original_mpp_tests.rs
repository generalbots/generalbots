//! P08 — original MPP bytes stay exact and every edited/regenerated Project
//! copy is labelled as Project XML, never as a saved native `.mpp`.
use super::*;

use crate::import::{ImportFormat, ImportOptions, ProjectImportService};
use crate::retained_source::{canonical_content_type, RetainedSourceInput};

const MPP14_FIXTURE: &[u8] =
    include_bytes!("../../tests/fixtures/mpp/mpp14-nested.mpp");

fn caller(org: Uuid) -> AuthenticatedUser {
    AuthenticatedUser::new(Uuid::new_v4(), "p08-mpp-original".into())
        .with_organization(org)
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

async fn response_json(
    service: &Arc<ProjectService>,
    user: &AuthenticatedUser,
    project_id: Uuid,
    format: &str,
) -> (StatusCode, axum::http::HeaderMap, Vec<u8>) {
    let response = export_project(
        State(service.clone()),
        Extension(user.clone()),
        Path(project_id),
        Query(query(format)),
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

#[tokio::test]
async fn original_mpp_bytes_are_exact_and_never_relabelled_as_edited_xml() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let user = caller(org);
    let imported = ProjectImportService::new()
        .import(
            MPP14_FIXTURE,
            ImportOptions {
                format: ImportFormat::MsProjectMpp,
                organization_id: org,
                owner_id: owner,
                ..ImportOptions::default()
            },
        )
        .expect("MPP14 fixture imports");
    let source = RetainedSourceInput {
        source_kind: "ms_project_mpp".to_string(),
        filename: "Programme Plan.mpp".to_string(),
        content_type: canonical_content_type("ms_project_mpp").to_string(),
        bytes: MPP14_FIXTURE.to_vec(),
    };
    let project = service
        .import_data_durable_with_source(imported, Some(source))
        .await
        .expect("MPP import with retained source")
        .project;

    let response = export_project(
        State(service.clone()),
        Extension(user.clone()),
        Path(project.id),
        Query(query("original")),
    )
    .await
    .expect("original MPP response");
    assert_eq!(response.status(), StatusCode::OK);
    assert_eq!(
        response
            .headers()
            .get(axum::http::header::CONTENT_TYPE)
            .and_then(|value| value.to_str().ok()),
        Some("application/vnd.ms-project")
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
        disposition.contains("filename=\"Programme Plan.mpp\""),
        "{disposition}"
    );
    let body = axum::body::to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("MPP body");
    assert_eq!(body.as_ref(), MPP14_FIXTURE);

    let (status, _, info_body) =
        response_json(&service, &user, project.id, "original-info").await;
    assert_eq!(status, StatusCode::OK);
    let info: serde_json::Value = serde_json::from_slice(&info_body).expect("info JSON");
    assert_eq!(info["source_kind"], serde_json::json!("ms_project_mpp"));
    assert_eq!(info["filename"], serde_json::json!("Programme Plan.mpp"));
    assert_eq!(info["edited"], serde_json::json!(false));
    assert_eq!(info["preserved_available"], serde_json::json!(false));

    let (status, _, preserved_body) =
        response_json(&service, &user, project.id, "preserved").await;
    assert_eq!(status, StatusCode::CONFLICT);
    let preserved: serde_json::Value =
        serde_json::from_slice(&preserved_body).expect("preserved refusal JSON");
    assert_eq!(
        preserved["reason"],
        serde_json::json!("unsupported_source_kind")
    );
    assert_eq!(preserved["fallback_format"], serde_json::json!("xml"));
    assert_eq!(
        preserved["fallback_is_regenerated"],
        serde_json::json!(true)
    );

    let (status, headers, xml_body) =
        response_json(&service, &user, project.id, "xml").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers
            .get("x-gb-export-format")
            .and_then(|value| value.to_str().ok()),
        Some("ms-project-xml")
    );
    let xml_disposition = headers
        .get(axum::http::header::CONTENT_DISPOSITION)
        .and_then(|value| value.to_str().ok())
        .unwrap_or("");
    assert!(xml_disposition.ends_with(".xml\""), "{xml_disposition}");
    assert!(!xml_disposition.contains(".mpp"), "{xml_disposition}");
    assert!(xml_body.starts_with(b"<?xml"));
    assert_ne!(xml_body.as_slice(), MPP14_FIXTURE);

    let (status, _, preflight_body) =
        response_json(&service, &user, project.id, "mpp-preflight").await;
    assert_eq!(status, StatusCode::OK);
    let preflight: serde_json::Value =
        serde_json::from_slice(&preflight_body).expect("preflight JSON");
    assert_eq!(preflight["source_present"], serde_json::json!(true));
    assert_eq!(
        preflight["source_bytes_preserved"],
        serde_json::json!(true)
    );
    assert_eq!(
        preflight["native_write_available"],
        serde_json::json!(false)
    );

    let (status, headers, refused_body) =
        response_json(&service, &user, project.id, "mpp").await;
    assert_eq!(status, StatusCode::NOT_IMPLEMENTED);
    assert!(headers
        .get(axum::http::header::CONTENT_DISPOSITION)
        .is_none());
    let refused: serde_json::Value =
        serde_json::from_slice(&refused_body).expect("refusal JSON");
    assert_eq!(refused["error"], serde_json::json!("unsupported_format"));
    assert_eq!(
        refused["source_bytes_preserved"],
        serde_json::json!(true)
    );
    assert!(!String::from_utf8_lossy(&refused_body).contains(".mpp\""));
}
