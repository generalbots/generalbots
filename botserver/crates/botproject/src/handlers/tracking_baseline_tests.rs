//! P06 — baseline slot creation requires write authorization and explicit approval.
use super::*;

use crate::import::{ImportFormat, ImportOptions, ProjectImportService};

const XML: &str = r#"<?xml version="1.0" encoding="UTF-8" standalone="yes"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>P06 baseline approval</Name>
  <StartDate>2026-09-01T08:00:00</StartDate>
  <MinutesPerDay>480</MinutesPerDay>
  <Tasks>
    <Task><UID>1</UID><Name>Build</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-01T08:00:00</Start><Finish>2026-09-01T17:00:00</Finish><Duration>PT8H</Duration></Task>
  </Tasks>
</Project>"#;

fn caller(org: Uuid, user_id: Uuid) -> AuthenticatedUser {
    AuthenticatedUser::new(user_id, "p06-baseline".into()).with_organization(org)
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

fn request(
    approved: bool,
    approved_by: Option<&str>,
    base_revision: u64,
) -> CreateBaselineRequest {
    CreateBaselineRequest {
        slot: 0,
        name: Some("Baseline".to_string()),
        author: Some("PM".to_string()),
        reason: "Approved contract baseline".to_string(),
        approved_by: approved_by.map(str::to_string),
        approved,
        effective_at: None,
        base_revision: Some(base_revision),
    }
}

async fn create(
    service: &Arc<ProjectService>,
    user: &AuthenticatedUser,
    project_id: Uuid,
    request: CreateBaselineRequest,
) -> Result<Json<serde_json::Value>, ApiError> {
    create_baseline(
        State(service.clone()),
        Extension(user.clone()),
        Path(project_id),
        Json(request),
    )
    .await
}

#[tokio::test]
async fn baseline_changes_require_write_access_and_explicit_approval() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let owner = Uuid::new_v4();
    let project = stored_project(&service, org, owner).await;
    let owner_user = caller(org, owner);
    let intruder = caller(org, Uuid::new_v4());

    let error = create(
        &service,
        &intruder,
        project.id,
        request(true, Some("Owner"), project.revision),
    )
    .await
    .expect_err("non-owner baseline change refused");
    assert_eq!(error.0, StatusCode::FORBIDDEN);

    for (approved, approved_by) in [(false, Some("Owner")), (true, None)] {
        let error = create(
            &service,
            &owner_user,
            project.id,
            request(approved, approved_by, project.revision),
        )
        .await
        .expect_err("explicit approval is required");
        assert_eq!(error.0, StatusCode::BAD_REQUEST);
    }
    let unchanged = service
        .get_project(project.id)
        .await
        .expect("project remains");
    assert!(unchanged.baselines.is_empty());
    assert_eq!(unchanged.revision, project.revision);

    let response = create(
        &service,
        &owner_user,
        project.id,
        request(true, Some("Owner"), project.revision),
    )
    .await
    .expect("approved baseline created");
    assert_eq!(response.0["baseline"]["slot"], serde_json::json!(0));
    assert_eq!(
        response.0["baseline"]["revisions"][0]["approval"]["approved_by"],
        serde_json::json!("Owner")
    );
    let stored = service
        .get_project(project.id)
        .await
        .expect("baseline persisted");
    assert_eq!(stored.baselines.len(), 1);
    assert_eq!(stored.baselines[0].slot, 0);
    assert!(stored.baselines[0].revisions[0].approval.approved);
    assert_eq!(stored.baselines[0].revisions[0].approval.approved_by, "Owner");
    assert!(stored.revision > project.revision);
}
