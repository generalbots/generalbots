//! P07/P08 — strict base-revision/approval binding, atomic outcomes and
//! honest source-kind / regenerated XML copy behavior for revision imports.
use super::*;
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

const NEXT_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>P07 Plan</Name>
  <StartDate>2026-09-07T00:00:00</StartDate>
  <MinutesPerDay>480</MinutesPerDay>
  <SourcePlanId>plan-p07</SourcePlanId>
  <Tasks>
    <Task><UID>1</UID><Name>Design third</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-07T00:00:00</Start><Finish>2026-09-08T00:00:00</Finish><Duration>PT16H</Duration></Task>
  </Tasks>
</Project>"#;

fn caller(org: Uuid) -> AuthenticatedUser {
    AuthenticatedUser::new(Uuid::new_v4(), "p07-revision".into()).with_organization(org)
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
    decisions: Vec<RevisionDecision>,
) -> ParsedImport {
    ParsedImport {
        bytes: bytes.to_vec(),
        filename: filename.to_string(),
        explicit_format: None,
        project_id: Some(project_id),
        base_revision,
        decisions,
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

fn error_json(error: ApiError) -> (StatusCode, serde_json::Value) {
    let (status, Json(body)) = error;
    (status, body)
}

#[tokio::test]
async fn preview_and_apply_require_current_base_revision_and_approval_token() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let user = caller(org);
    let (project, _) = stored_plan(&service, org, user.user_id).await;
    let before_source = service
        .authorized_retained_source(project.id, org)
        .await
        .expect("retained source");

    let (status, body) = error_json(
        preview_json(
            &service,
            &user,
            upload(REV_XML.as_bytes(), "revision.xml", project.id, None, None, vec![]),
        )
        .await
        .expect_err("preview without base_revision is refused"),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], serde_json::json!("base_revision_required"));
    assert!(body["error"].as_str().unwrap_or("").contains("base_revision"));

    let (status, body) = error_json(
        preview_json(
            &service,
            &user,
            upload(REV_XML.as_bytes(), "revision.xml", project.id, Some(99), None, vec![]),
        )
        .await
        .expect_err("stale preview base revision is refused"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("revision_conflict"));
    assert_eq!(body["expected_revision"], serde_json::json!(99));
    assert_eq!(body["current_revision"], serde_json::json!(1));

    let preview = preview_json(
        &service,
        &user,
        upload(REV_XML.as_bytes(), "revision.xml", project.id, Some(1), None, vec![]),
    )
    .await
    .expect("preview with current base succeeds");
    assert_eq!(preview.base_revision, Some(1));
    assert_eq!(preview.target_project_id, Some(project.id));
    assert_eq!(preview.source_kind, "ms_project_xml");
    assert!(preview.output_filename.ends_with(".xml"));
    assert!(!preview.output_filename.contains(' '));
    assert_eq!(preview.internal_save_status, "preview_only_not_saved");
    assert!(!preview.approval_token.is_empty());

    let (status, body) = error_json(
        compare_result(
            &service,
            &user,
            upload(
                REV_XML.as_bytes(),
                "revision.xml",
                project.id,
                None,
                Some(&preview.approval_token),
                vec![],
            ),
        )
        .await
        .expect_err("apply without base_revision is refused"),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], serde_json::json!("base_revision_required"));

    let (status, body) = error_json(
        compare_result(
            &service,
            &user,
            upload(
                REV_XML.as_bytes(),
                "revision.xml",
                project.id,
                Some(99),
                Some(&preview.approval_token),
                vec![],
            ),
        )
        .await
        .expect_err("apply with stale base revision is refused"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("revision_conflict"));

    let (status, body) = error_json(
        compare_result(
            &service,
            &user,
            upload(REV_XML.as_bytes(), "revision.xml", project.id, Some(1), None, vec![]),
        )
        .await
        .expect_err("apply without approval token is refused"),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], serde_json::json!("approval_token_required"));

    let (status, body) = error_json(
        compare_result(
            &service,
            &user,
            upload(
                REV_XML.as_bytes(),
                "revision.xml",
                project.id,
                Some(1),
                Some("stale-approval-token"),
                vec![],
            ),
        )
        .await
        .expect_err("stale approval token is refused"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("stale_preview"));
    assert_eq!(body["expected_base_revision"], serde_json::json!(1));

    let unchanged = service.get_project(project.id).await.expect("project");
    assert_eq!(unchanged.revision, 1);
    assert_eq!(unchanged.name, "P07 Plan");
    assert_eq!(
        service
            .authorized_retained_source(project.id, org)
            .await
            .expect("source")
            .decode_bytes()
            .expect("bytes"),
        before_source.decode_bytes().expect("bytes")
    );

    let applied = compare_result(
        &service,
        &user,
        upload(
            REV_XML.as_bytes(),
            "revision.xml",
            project.id,
            Some(1),
            Some(&preview.approval_token),
            vec![],
        ),
    )
    .await
    .expect("valid preview approval applies");
    assert_eq!(applied.revision, 2);
    assert!(!applied.idempotent);
    assert!(applied.rollback_id.is_some());
    assert_eq!(
        applied
            .tasks
            .iter()
            .find(|task| task.meta.source.source_uid == Some(1))
            .map(|task| task.name.as_str()),
        Some("Design revised")
    );
    let retained = service
        .authorized_retained_source(project.id, org)
        .await
        .expect("revision source retained");
    assert_eq!(retained.source_kind, "ms_project_xml");
    assert_eq!(retained.filename, "revision.xml");
    assert_eq!(retained.content_type, "application/xml");
    assert_eq!(
        retained.decode_bytes().expect("bytes"),
        REV_XML.as_bytes().to_vec()
    );
}

#[tokio::test]
async fn stale_preview_token_after_project_change_and_missing_restore_base_are_refused() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let user = caller(org);
    let (project, _) = stored_plan(&service, org, user.user_id).await;

    let preview = preview_json(
        &service,
        &user,
        upload(REV_XML.as_bytes(), "revision.xml", project.id, Some(1), None, vec![]),
    )
    .await
    .expect("preview at revision 1");
    let applied = compare_result(
        &service,
        &user,
        upload(
            REV_XML.as_bytes(),
            "revision.xml",
            project.id,
            Some(1),
            Some(&preview.approval_token),
            vec![],
        ),
    )
    .await
    .expect("apply revision at base 1");
    assert_eq!(applied.revision, 2);

    // A preview taken at revision 2 becomes stale after another edit bumps the
    // project to revision 3; applying it with the current base must be refused.
    let preview_at_2 = preview_json(
        &service,
        &user,
        upload(NEXT_XML.as_bytes(), "next.xml", project.id, Some(2), None, vec![]),
    )
    .await
    .expect("preview at revision 2");
    let mut task = service
        .get_tasks_for_project(project.id)
        .await
        .into_iter()
        .find(|task| task.meta.source.source_uid == Some(1))
        .expect("task UID 1");
    task.name = "Design local edit".to_string();
    let bumped = service
        .update_task_durable(task, Some(2))
        .await
        .expect("local edit commits")
        .expect("task exists");
    assert_eq!(bumped.name, "Design local edit");
    let after_edit = service.get_project(project.id).await.expect("project");
    assert_eq!(after_edit.revision, 3);

    let (status, body) = error_json(
        compare_result(
            &service,
            &user,
            upload(
                NEXT_XML.as_bytes(),
                "next.xml",
                project.id,
                Some(2),
                Some(&preview_at_2.approval_token),
                vec![],
            ),
        )
        .await
        .expect_err("stale base revision refuses before write"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("revision_conflict"));

    let (status, body) = error_json(
        compare_result(
            &service,
            &user,
            upload(
                NEXT_XML.as_bytes(),
                "next.xml",
                project.id,
                Some(3),
                Some(&preview_at_2.approval_token),
                vec![],
            ),
        )
        .await
        .expect_err("stale approval token refuses before write"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("stale_preview"));
    let intact = service.get_tasks_for_project(project.id).await;
    assert_eq!(
        intact
            .iter()
            .find(|task| task.meta.source.source_uid == Some(1))
            .map(|task| task.name.as_str()),
        Some("Design local edit")
    );
    assert_eq!(
        service.get_project(project.id).await.expect("project").revision,
        3
    );

    let rollback_id = applied.rollback_id.expect("revision rollback id");
    let (status, body) = error_json(
        restore_project_revision(
            State(service.clone()),
            Extension(user.clone()),
            Path((project.id, rollback_id)),
            Json(RestoreRollbackRequest { base_revision: None }),
        )
        .await
        .expect_err("restore without base_revision is refused"),
    );
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert_eq!(body["code"], serde_json::json!("base_revision_required"));
    let (status, body) = error_json(
        restore_project_revision(
            State(service.clone()),
            Extension(user.clone()),
            Path((project.id, rollback_id)),
            Json(RestoreRollbackRequest { base_revision: Some(2) }),
        )
        .await
        .expect_err("stale restore base revision is refused"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(body["code"], serde_json::json!("revision_conflict"));
    assert_eq!(
        service.get_project(project.id).await.expect("project").revision,
        3
    );
}

#[path = "revision_auth_tests.rs"]
mod revision_auth_tests;
