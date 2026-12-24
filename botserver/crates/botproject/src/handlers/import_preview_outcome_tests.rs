//! P08 — the preview exposes source kind, warnings, schedule precision,
//! affected tasks, internal save status and the exact output filename before
//! anything is committed, including the already-applied state.
use super::import_revision::{compare_import_request, preview_import_request, ParsedImport};
use super::*;

use crate::import::{ImportFormat, ImportOptions, ProjectImportService};

const DATE_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Preview Plan</Name>
  <StartDate>2026-09-07T00:00:00</StartDate>
  <MinutesPerDay>480</MinutesPerDay>
  <SourcePlanId>plan-preview</SourcePlanId>
  <Tasks>
    <Task><UID>1</UID><Name>Design</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-07T00:00:00</Start><Finish>2026-09-08T00:00:00</Finish><Duration>PT16H</Duration></Task>
  </Tasks>
</Project>"#;

const TIMED_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Timed Plan</Name>
  <StartDate>2026-09-07T09:00:00Z</StartDate>
  <MinutesPerDay>480</MinutesPerDay>
  <SourcePlanId>plan-timed</SourcePlanId>
  <Tasks>
    <Task><UID>1</UID><Name>Design</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-07T09:00:00Z</Start><Finish>2026-09-07T17:00:00Z</Finish><Duration>PT8H</Duration></Task>
  </Tasks>
</Project>"#;

const REVISED_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<Project xmlns="http://schemas.microsoft.com/project">
  <Name>Preview Plan</Name>
  <StartDate>2026-09-07T00:00:00</StartDate>
  <MinutesPerDay>480</MinutesPerDay>
  <SourcePlanId>plan-preview</SourcePlanId>
  <Tasks>
    <Task><UID>1</UID><Name>Design revised</Name><WBS>1</WBS><OutlineLevel>1</OutlineLevel><Start>2026-09-07T00:00:00</Start><Finish>2026-09-08T00:00:00</Finish><Duration>PT16H</Duration></Task>
  </Tasks>
</Project>"#;

fn caller(org: Uuid) -> AuthenticatedUser {
    AuthenticatedUser::new(Uuid::new_v4(), "p08-preview".into()).with_organization(org)
}

fn import_xml(bytes: &[u8], org: Uuid, owner: Uuid) -> crate::import::ImportResult {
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

fn upload(
    bytes: &[u8],
    filename: &str,
    project_id: Option<Uuid>,
    base_revision: Option<u64>,
    approval_token: Option<&str>,
) -> ParsedImport {
    ParsedImport {
        bytes: bytes.to_vec(),
        filename: filename.to_string(),
        explicit_format: None,
        project_id,
        base_revision,
        decisions: Vec::new(),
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

#[tokio::test]
async fn preview_exposes_metadata_warnings_and_exact_output_filename() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let user = caller(org);

    let date_preview = preview_json(
        &service,
        &user,
        upload(DATE_XML.as_bytes(), "plan.xml", None, None, None),
    )
    .await
    .expect("date preview");
    assert_eq!(date_preview.source_kind, "ms_project_xml");
    assert_eq!(date_preview.schedule_precision, "date");
    assert_eq!(date_preview.internal_save_status, "preview_only_not_saved");
    assert_eq!(date_preview.output_filename, "Preview-Plan.xml");
    assert_eq!(date_preview.task_count, 1);
    assert_eq!(date_preview.affected_tasks.len(), 1);
    assert_eq!(date_preview.affected_tasks[0].source_uid, Some(1));
    assert_eq!(date_preview.affected_tasks[0].kind, "added");
    assert!(date_preview.warnings.is_empty());

    let timed_preview = preview_json(
        &service,
        &user,
        upload(TIMED_XML.as_bytes(), "timed.xml", None, None, None),
    )
    .await
    .expect("timed preview");
    assert_eq!(timed_preview.schedule_precision, "minute");
    assert!(timed_preview
        .warnings
        .iter()
        .any(|warning| warning.code == "TIMEZONE_OFFSET_DROPPED"));

    let long_name = "A".repeat(300);
    let long_xml = DATE_XML.replace("Preview Plan", &long_name);
    let long_preview = preview_json(
        &service,
        &user,
        upload(long_xml.as_bytes(), "long.xml", None, None, None),
    )
    .await
    .expect("long-name preview");
    assert_eq!(long_preview.output_filename, "download.xml");
    assert_eq!(
        long_preview.output_filename,
        crate::export_download_filename::export_download_filename(&long_name, "xml")
    );
}

#[tokio::test]
async fn already_applied_revision_reports_saved_status_without_fake_new_work() {
    let service = Arc::new(ProjectService::new());
    let org = Uuid::new_v4();
    let user = caller(org);
    let imported = import_xml(DATE_XML.as_bytes(), org, user.user_id);
    let project = service
        .import_data_durable(imported)
        .await
        .expect("base stored")
        .project;

    let preview = preview_json(
        &service,
        &user,
        upload(
            REVISED_XML.as_bytes(),
            "revision.xml",
            Some(project.id),
            Some(1),
            None,
        ),
    )
    .await
    .expect("revision preview");
    assert_eq!(preview.internal_save_status, "preview_only_not_saved");
    assert!(!preview.already_applied);
    assert_eq!(preview.output_filename, "Preview-Plan.xml");

    let applied = compare_import_request(
        &service,
        &user,
        upload(
            REVISED_XML.as_bytes(),
            "revision.xml",
            Some(project.id),
            Some(1),
            Some(&preview.approval_token),
        ),
    )
    .await
    .expect("revision applies")
    .0;
    assert_eq!(applied.revision, 2);

    let repeated = preview_json(
        &service,
        &user,
        upload(
            REVISED_XML.as_bytes(),
            "revision.xml",
            Some(project.id),
            Some(2),
            None,
        ),
    )
    .await
    .expect("repeat preview");
    assert!(repeated.already_applied);
    assert_eq!(repeated.internal_save_status, "already_applied");
    assert!(repeated
        .affected_tasks
        .iter()
        .all(|task| task.kind != "changed" || task.source_uid != Some(1)));
}
