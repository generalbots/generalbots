//! P06 — HTTP export boundary refuses unknown resource unit scaling versions.
use super::*;

use crate::import::{ImportFormat, ImportOptions, ProjectImportService};

const XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>P06 HTTP export boundary</Name>
  <StartDate>2026-09-01T08:00:00</StartDate>
  <FinishDate>2026-09-01T17:00:00</FinishDate>
  <MinutesPerDay>480</MinutesPerDay>
  <Tasks>
    <Task>
      <UID>1</UID>
      <Name>Build</Name>
      <WBS>1</WBS>
      <OutlineLevel>1</OutlineLevel>
      <Start>2026-09-01T08:00:00</Start>
      <Finish>2026-09-01T17:00:00</Finish>
      <Duration>PT8H</Duration>
    </Task>
  </Tasks>
  <Resources>
    <Resource>
      <UID>7</UID>
      <Name>Crew</Name>
      <Type>1</Type>
      <MaxUnits>0.5</MaxUnits>
    </Resource>
  </Resources>
  <Assignments>
    <Assignment>
      <UID>3</UID>
      <TaskUID>1</TaskUID>
      <ResourceUID>7</ResourceUID>
      <Units>0.5</Units>
      <Work>PT4H</Work>
    </Assignment>
  </Assignments>
</Project>"#;

fn caller(org: Uuid) -> AuthenticatedUser {
    AuthenticatedUser::new(Uuid::new_v4(), "p06-export".into()).with_organization(org)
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

async fn stored_project(
    service: &Arc<ProjectService>,
    org: Uuid,
    owner: Uuid,
) -> Project {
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

async fn export_response(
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
        .expect("response body")
        .to_vec();
    (status, headers, body)
}

#[tokio::test]
async fn xml_export_refuses_unknown_project_units_and_returns_no_file() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let user = caller(org);
    let project = stored_project(&service, org, owner).await;

    let mut snapshot = service
        .export_snapshot_json(org)
        .await
        .expect("snapshot exports");
    snapshot["projects"][0]["settings"]["resource_units_version"] = serde_json::json!(9);
    let refused_service = Arc::new(ProjectService::new());
    refused_service
        .load_snapshot_json(snapshot)
        .await
        .expect("unknown version snapshot loads leniently for inspection");

    for format in ["xml", "mpp-legacy-xml"] {
        let (status, headers, body) =
            export_response(&refused_service, &user, project.id, format).await;
        assert_eq!(status, StatusCode::CONFLICT, "{format} must refuse");
        assert!(
            headers
                .get(axum::http::header::CONTENT_DISPOSITION)
                .is_none(),
            "{format} must not offer a file download"
        );
        assert!(
            headers.get("x-gb-export-format").is_none(),
            "{format} must not label a successful export"
        );
        let payload: serde_json::Value = serde_json::from_slice(&body).expect("refusal JSON");
        assert_eq!(payload["code"], serde_json::json!("resource_units_unknown"));
        assert_eq!(payload["entity"], serde_json::json!("project"));
        assert_eq!(payload["project_version"], serde_json::json!(9));
        assert_eq!(payload["durable"], serde_json::json!(false));
        assert!(payload["error"]
            .as_str()
            .unwrap_or("")
            .contains("unknown resource unit scaling version"));
        let text = String::from_utf8_lossy(&body);
        assert!(!text.contains("<Project"));
        assert!(!text.contains("<MaxUnits>"));
    }

    let (status, headers, body) = export_response(&service, &user, project.id, "xml").await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(
        headers
            .get("x-gb-export-format")
            .and_then(|value| value.to_str().ok()),
        Some("ms-project-xml")
    );
    let text = String::from_utf8_lossy(&body);
    assert!(text.contains("<MaxUnits>0.5</MaxUnits>"));
    assert!(text.contains("<Units>0.5</Units>"));
}

#[tokio::test]
async fn xml_export_refuses_unknown_resource_units_without_writing() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let user = caller(org);
    let project = stored_project(&service, org, owner).await;

    let mut snapshot = service
        .export_snapshot_json(org)
        .await
        .expect("snapshot exports");
    snapshot["resources"][0]["units_version"] = serde_json::json!(9);
    let refused_service = Arc::new(ProjectService::new());
    refused_service
        .load_snapshot_json(snapshot)
        .await
        .expect("snapshot loads leniently for inspection");

    let before = refused_service.export_snapshot_json(org).await.expect("snapshot");
    let (status, headers, body) =
        export_response(&refused_service, &user, project.id, "xml").await;
    assert_eq!(status, StatusCode::CONFLICT);
    assert!(headers
        .get(axum::http::header::CONTENT_DISPOSITION)
        .is_none());
    let payload: serde_json::Value = serde_json::from_slice(&body).expect("refusal JSON");
    assert_eq!(payload["code"], serde_json::json!("resource_units_unknown"));
    assert_eq!(payload["entity"], serde_json::json!("resource"));
    assert_eq!(payload["source_uid"], serde_json::json!(7));
    assert_eq!(payload["record_version"], serde_json::json!(9));
    assert_eq!(payload["name"], serde_json::json!("Crew"));
    assert!(!String::from_utf8_lossy(&body).contains("<Project"));

    let after = refused_service.export_snapshot_json(org).await.expect("snapshot");
    assert_eq!(
        after, before,
        "a refused export must not rewrite or normalize stored provenance"
    );
    assert_eq!(
        after["resources"][0]["units_version"],
        serde_json::json!(9)
    );
}

#[tokio::test]
async fn durable_import_and_revision_write_refuse_unknown_units_before_commit() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let owner = Uuid::new_v4();

    let mut imported = ProjectImportService::new()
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
    let refused_project_id = imported.project.id;
    imported.project.settings.resource_units_version = 9;
    let error = service
        .import_data_durable(imported)
        .await
        .expect_err("unknown units import must not commit");
    assert!(matches!(error, ProjectStoreError::InvalidResourceUnits(_)));
    assert!(
        service.get_project(refused_project_id).await.is_none(),
        "refused import leaves no project row"
    );

    let project = stored_project(&service, org, owner).await;
    let mut invalid = ProjectImportService::new()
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
    invalid.project.id = project.id;
    invalid.project.organization_id = org;
    invalid.project.owner_id = owner;
    invalid.project.settings.resource_units_version = 9;
    let error = service
        .apply_revision_durable(
            project.id,
            Some(project.revision),
            "p06-unknown-units".to_string(),
            crate::revision::RevisionApplyOutput {
                project: invalid.project,
                tasks: invalid.tasks,
                resources: invalid.resources,
                assignments: invalid.assignments,
                applied_changes: crate::revision::RevisionChangeSummary::default(),
                warnings: Vec::new(),
            },
        )
        .await
        .expect_err("unknown units revision must not commit");
    assert!(matches!(error, ProjectStoreError::InvalidResourceUnits(_)));
    let unchanged = service
        .get_project(project.id)
        .await
        .expect("stored project remains");
    assert_eq!(unchanged.revision, project.revision);
    assert_eq!(
        unchanged.settings.resource_units_version,
        RESOURCE_UNITS_PERCENT_VERSION
    );
}
