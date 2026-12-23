use super::*;

use botsecurity_core::upload_policy::{self, UploadClass};
use crate::revision::{self, RevisionApplyResult, RevisionDecision, RevisionError};

struct ParsedImport {
    bytes: Vec<u8>,
    filename: String,
    explicit_format: Option<String>,
    project_id: Option<Uuid>,
    base_revision: Option<u64>,
    decisions: Vec<RevisionDecision>,
    approval_token: Option<String>,
    idempotency_key: Option<String>,
}

#[derive(Deserialize)]
pub struct RestoreRollbackRequest {
    #[serde(default)]
    pub base_revision: Option<u64>,
}

async fn parse_import_multipart(
    headers: &axum::http::HeaderMap,
    mut multipart: Multipart,
) -> Result<ParsedImport, ApiError> {
    if let Err(error) = upload_policy::check_declared_length(UploadClass::ProjectImport, headers) {
        return Err(upload_policy::rejection_json(&error, headers));
    }
    let mut file_bytes: Option<Vec<u8>> = None;
    let mut filename = "import.xml".to_string();
    let mut content_type = String::new();
    let mut explicit_format: Option<String> = None;
    let mut project_id: Option<Uuid> = None;
    let mut base_revision: Option<u64> = None;
    let mut decisions: Vec<RevisionDecision> = Vec::new();
    let mut approval_token: Option<String> = None;

    while let Ok(Some(field)) = multipart.next_field().await {
        match field.name() {
            Some("file") => {
                if let Some(name) = field.file_name() {
                    filename = name.to_string();
                }
                content_type = field
                    .content_type()
                    .map(str::to_string)
                    .unwrap_or_else(String::new);
                match field.bytes().await {
                    Ok(bytes) => file_bytes = Some(bytes.to_vec()),
                    Err(error) => {
                        return Err(bad_request(&format!("Failed to read file: {error}")));
                    }
                }
            }
            Some("format") => {
                if let Ok(text) = field.text().await {
                    explicit_format = Some(text);
                }
            }
            Some("project_id") | Some("target_project_id") => {
                if let Ok(text) = field.text().await {
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        project_id = Some(
                            Uuid::parse_str(trimmed)
                                .map_err(|_| bad_request("project_id must be a UUID"))?,
                        );
                    }
                }
            }
            Some("base_revision") => {
                if let Ok(text) = field.text().await {
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        base_revision = Some(
                            trimmed
                                .parse::<u64>()
                                .map_err(|_| bad_request("base_revision must be a number"))?,
                        );
                    }
                }
            }
            Some("approval_token") => {
                if let Ok(text) = field.text().await {
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        approval_token = Some(trimmed.to_string());
                    }
                }
            }
            Some("decisions") => {
                if let Ok(text) = field.text().await {
                    let trimmed = text.trim();
                    if !trimmed.is_empty() {
                        let value: serde_json::Value = serde_json::from_str(trimmed)
                            .map_err(|_| bad_request("decisions must be a JSON array"))?;
                        let list = value
                            .get("decisions")
                            .cloned()
                            .unwrap_or(value);
                        decisions = serde_json::from_value(list)
                            .map_err(|_| bad_request("decisions contains an invalid decision"))?;
                    }
                }
            }
            _ => {}
        }
    }

    let bytes = file_bytes.ok_or_else(|| bad_request("No file uploaded"))?;
    let upload = upload_policy::validate_upload(
        UploadClass::ProjectImport,
        &filename,
        &content_type,
        &bytes,
    )
    .map_err(|error| upload_policy::rejection_json(&error, headers))?;
    let idempotency_key = headers
        .get("Idempotency-Key")
        .and_then(|value| value.to_str().ok())
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string);
    Ok(ParsedImport {
        bytes,
        filename: upload.filename,
        explicit_format,
        project_id,
        base_revision,
        decisions,
        approval_token,
        idempotency_key,
    })
}

fn upload_format(filename: &str, explicit: Option<&str>) -> ImportFormat {
    match explicit.map(str::to_lowercase).as_deref() {
        Some("xml") | Some("ms_project_xml") => ImportFormat::MsProjectXml,
        Some("mpp") | Some("ms_project_mpp") => ImportFormat::MsProjectMpp,
        Some("csv") => ImportFormat::Csv,
        Some("json") => ImportFormat::Json,
        _ => {
            let lower = filename.to_lowercase();
            if lower.ends_with(".mpp") {
                ImportFormat::MsProjectMpp
            } else if lower.ends_with(".csv") {
                ImportFormat::Csv
            } else if lower.ends_with(".json") {
                ImportFormat::Json
            } else {
                ImportFormat::MsProjectXml
            }
        }
    }
}

fn import_upload(
    upload: &ParsedImport,
    user: &AuthenticatedUser,
) -> Result<crate::import::ImportResult, ApiError> {
    let options = ImportOptions {
        format: upload_format(&upload.filename, upload.explicit_format.as_deref()),
        organization_id: user_org(user),
        owner_id: user.user_id,
        idempotency_key: upload.idempotency_key.clone(),
        ..ImportOptions::default()
    };
    let importer = ProjectImportService::new();
    let result = importer
        .import(&upload.bytes[..], options)
        .map_err(|error| bad_request(&error))?;
    crate::import::enforce_import_limits(&result).map_err(|error| {
        log::warn!(
            "project revision import refused before storage: code={} found={} limit={}",
            error.code(),
            error.found,
            error.limit
        );
        bad_request(&error.message())
    })?;
    Ok(result)
}

fn revision_api_error(error: RevisionError) -> ApiError {
    match error {
        RevisionError::NotFound => not_found("Project not found"),
        RevisionError::LineageMismatch(message) => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": message,
                "code": "lineage_mismatch",
                "requires_decision": "import_as_new",
            })),
        ),
        RevisionError::MissingDecision(message) => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": message,
                "code": "decision_required",
            })),
        ),
        RevisionError::InvalidDecision(message) => bad_request(&message),
        RevisionError::ScheduleConflict(message) => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": message,
                "code": "schedule_blocked",
            })),
        ),
        RevisionError::InvalidResourceUnits(message) => (
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": message,
                "code": "resource_units_unknown",
            })),
        ),
    }
}

/// Preview either a new import or a comparison against an existing project.
/// Nothing is written; duplicate UIDs and unresolved references are named.
pub async fn preview_project_import(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: axum::http::HeaderMap,
    multipart: Multipart,
) -> Result<Json<crate::revision::ImportPreview>, ApiError> {
    if user.user_id.is_nil() {
        return Err(forbidden());
    }
    let upload = parse_import_multipart(&headers, multipart).await?;
    let result = import_upload(&upload, &user)?;
    let Some(project_id) = upload.project_id else {
        return Ok(Json(revision::preview_import(
            None,
            &[],
            &[],
            &[],
            &result,
        )));
    };
    let project = require_project(&service, &user, project_id).await?;
    if let Some(base) = upload.base_revision {
        if project.revision != base {
            return Err(store_error(ProjectStoreError::Conflict {
                project_id,
                expected: base,
                actual: project.revision,
            }));
        }
    }
    let tasks = service.get_tasks_for_project(project_id).await;
    let resources = service.get_resources_for_project(project_id).await;
    let assignments = service.get_assignments_for_project(project_id).await;
    Ok(Json(revision::preview_import(
        Some(&project),
        &tasks,
        &resources,
        &assignments,
        &result,
    )))
}

/// Apply a reviewed revision as one durable write. Conflicts must be resolved
/// with explicit decisions; reimporting the same revision is idempotent.
pub async fn compare_project_import(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    headers: axum::http::HeaderMap,
    multipart: Multipart,
) -> Result<Json<RevisionApplyResult>, ApiError> {
    if user.user_id.is_nil() {
        return Err(forbidden());
    }
    let upload = parse_import_multipart(&headers, multipart).await?;
    let project_id = upload
        .project_id
        .ok_or_else(|| bad_request("project_id is required to compare an import"))?;
    let project = require_project(&service, &user, project_id).await?;
    if let Some(base) = upload.base_revision {
        if project.revision != base {
            return Err(store_error(ProjectStoreError::Conflict {
                project_id,
                expected: base,
                actual: project.revision,
            }));
        }
    }
    let result = import_upload(&upload, &user)?;
    let tasks = service.get_tasks_for_project(project_id).await;
    let resources = service.get_resources_for_project(project_id).await;
    let assignments = service.get_assignments_for_project(project_id).await;
    let preview = revision::preview_import(
        Some(&project),
        &tasks,
        &resources,
        &assignments,
        &result,
    );
    let presented_token = upload
        .approval_token
        .as_deref()
        .ok_or_else(|| bad_request("approval_token from the preview is required to apply"))?;
    if presented_token != preview.approval_token.as_str() {
        return Err((
            StatusCode::CONFLICT,
            Json(serde_json::json!({
                "error": "The previewed approval is stale: the source, current project revision or affected entity set changed. Preview the revision again before applying.",
                "code": "stale_preview",
                "durable": false,
            })),
        ));
    }
    let output = revision::apply_import(
        &project,
        &tasks,
        &resources,
        &assignments,
        &result,
        &upload.decisions,
    )
    .map_err(revision_api_error)?;
    let apply_key = revision::revision_apply_key(project_id, &result);
    let source_kind = result
        .project
        .settings
        .source_kind
        .clone()
        .unwrap_or_else(|| {
            upload_format(&upload.filename, upload.explicit_format.as_deref())
                .as_str()
                .to_string()
        });
    let retained_filename = if upload.filename.trim().is_empty() {
        format!(
            "{}.{}",
            crate::export::sanitize_filename(&result.project.name),
            extension_for_source_kind(&source_kind)
        )
    } else {
        upload.filename.clone()
    };
    let retained_source = RetainedSourceInput {
        source_kind: source_kind.clone(),
        filename: retained_filename,
        content_type: canonical_content_type(&source_kind).to_string(),
        bytes: upload.bytes.clone(),
    };
    let applied = service
        .apply_revision_durable_with_source(
            project_id,
            Some(project.revision),
            apply_key,
            output,
            Some(retained_source),
        )
        .await
        .map_err(store_error)?;
    Ok(Json(applied))
}

/// Restore the snapshot captured before an applied revision.
pub async fn restore_project_revision(
    State(service): State<Arc<ProjectService>>,
    Extension(user): Extension<AuthenticatedUser>,
    Path((project_id, rollback_id)): Path<(Uuid, Uuid)>,
    Json(request): Json<RestoreRollbackRequest>,
) -> Result<Json<RevisionApplyResult>, ApiError> {
    require_project(&service, &user, project_id).await?;
    lift_some(
        service
            .restore_revision_rollback_durable(project_id, rollback_id, request.base_revision)
            .await
            .map_err(store_error)?,
        "Rollback record not found",
    )
    .map(Json)
}

fn lift_some<T>(value: Option<T>, missing: &str) -> Result<T, ApiError> {
    match value {
        Some(value) => Ok(value),
        None => Err(not_found(missing)),
    }
}
