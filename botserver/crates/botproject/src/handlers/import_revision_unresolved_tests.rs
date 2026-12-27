//! P06 — unresolved references refuse revision apply before any durable write.
use super::import_revision::{compare_import_request, preview_import_request, ParsedImport};
use super::*;
use crate::retained_source::{canonical_content_type, RetainedSourceInput};
use crate::revision::RevisionDecision;

const BASE_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>P06 Plan</Name>
  <StartDate>2026-09-07T00:00:00</StartDate>
  <MinutesPerDay>480</MinutesPerDay>
  <SourcePlanId>plan-p06-unresolved</SourcePlanId>
  <Tasks>
    <Task><UID>1</UID><Name>Design</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-07T00:00:00</Start><Finish>2026-09-08T00:00:00</Finish><Duration>PT16H</Duration></Task>
  </Tasks>
</Project>"#;

const UNRESOLVED_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>P06 Plan</Name>
  <StartDate>2026-09-07T00:00:00</StartDate>
  <MinutesPerDay>480</MinutesPerDay>
  <SourcePlanId>plan-p06-unresolved</SourcePlanId>
  <Tasks>
    <Task><UID>1</UID><Name>Design revised</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-07T00:00:00</Start><Finish>2026-09-08T00:00:00</Finish><Duration>PT16H</Duration></Task>
  </Tasks>
  <Assignments>
    <Assignment>
      <UID>70</UID>
      <TaskUID>1</TaskUID>
      <ResourceUID>99</ResourceUID>
      <Units>1</Units>
      <Work>PT8H</Work>
      <Start>2026-09-07T00:00:00</Start>
      <Finish>2026-09-07T00:00:00</Finish>
      <Cost>0</Cost>
    </Assignment>
  </Assignments>
</Project>"#;

fn caller(org: Uuid) -> AuthenticatedUser {
    AuthenticatedUser::new(Uuid::new_v4(), "p06-revision".into()).with_organization(org)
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

async fn stored_base(service: &ProjectService, org: Uuid, owner: Uuid) -> Project {
    let result = ProjectImportService::new()
        .import(
            BASE_XML.as_bytes(),
            ImportOptions {
                format: ImportFormat::MsProjectXml,
                organization_id: org,
                owner_id: owner,
                ..ImportOptions::default()
            },
        )
        .expect("base fixture imports");
    service
        .import_data_durable_with_source(
            result,
            Some(RetainedSourceInput {
                source_kind: "ms_project_xml".to_string(),
                filename: "base.xml".to_string(),
                content_type: canonical_content_type("ms_project_xml").to_string(),
                bytes: BASE_XML.as_bytes().to_vec(),
            }),
        )
        .await
        .expect("base plan stored")
        .project
}

fn error_json(error: ApiError) -> (StatusCode, serde_json::Value) {
    let (status, Json(body)) = error;
    (status, body)
}

#[tokio::test]
async fn unresolved_assignment_source_refuses_apply_with_code_and_no_partial_write() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let user = caller(org);
    let project = stored_base(&service, org, user.user_id).await;
    let before_source = service
        .authorized_retained_source(project.id, org)
        .await
        .expect("retained source")
        .decode_bytes()
        .expect("source bytes");

    let preview = preview_import_request(
        &service,
        &user,
        upload(
            UNRESOLVED_XML.as_bytes(),
            "revision.xml",
            project.id,
            Some(1),
            None,
            vec![],
        ),
    )
    .await
    .map(|Json(preview)| preview)
    .expect("preview reports unresolved references");
    assert!(preview
        .unresolved_references
        .iter()
        .any(|issue| issue.code.contains("ASSIGNMENT_REF_MISSING")));
    assert!(preview
        .unresolved_references
        .iter()
        .any(|issue| issue.message.contains("missing task or resource")));
    assert!(!preview.can_apply_without_decisions);

    let (status, body) = error_json(
        compare_import_request(
            &service,
            &user,
            upload(
                UNRESOLVED_XML.as_bytes(),
                "revision.xml",
                project.id,
                Some(1),
                Some(&preview.approval_token),
                vec![],
            ),
        )
        .await
        .expect_err("unresolved reference must refuse apply"),
    );
    assert_eq!(status, StatusCode::CONFLICT);
    assert_eq!(
        body["code"],
        serde_json::json!("unresolved_references"),
        "typed refusal code"
    );
    assert!(body["error"]
        .as_str()
        .unwrap_or("")
        .contains("ASSIGNMENT_REF_MISSING"));

    let unchanged = service.get_project(project.id).await.expect("project");
    assert_eq!(unchanged.revision, 1);
    assert_eq!(unchanged.name, "P06 Plan");
    let tasks = service.get_tasks_for_project(project.id).await;
    assert_eq!(tasks.len(), 1);
    assert_eq!(tasks[0].name, "Design");
    assert!(service.get_resources_for_project(project.id).await.is_empty());
    assert!(service
        .get_assignments_for_project(project.id)
        .await
        .is_empty());
    let after_source = service
        .authorized_retained_source(project.id, org)
        .await
        .expect("retained source")
        .decode_bytes()
        .expect("source bytes");
    assert_eq!(after_source, before_source);
}
