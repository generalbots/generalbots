//! Drive persistence for legacy document ingestion. Reports, artifacts and the
//! idempotency manifest live under the bot's own `migration-import/documents/`
//! tree; secret content is never written (only the redaction audit).

use std::sync::Arc;

use botcore::shared::state::AppState;
use botdocs::ingest::{DocumentDryRunReport, IngestManifest};

use super::super::scope::TenantScope;

const ROOT: &str = "documents/";

pub(super) fn key(scope: &TenantScope, name: &str) -> String {
    scope.key(&format!("{ROOT}{name}"))
}

fn drive_of(
    state: &Arc<AppState>,
) -> Result<Arc<dyn botlib::traits::DriveRepository>, String> {
    state
        .drive
        .clone()
        .ok_or_else(|| "drive storage unavailable".to_string())
}

pub(super) async fn put_json(
    state: &Arc<AppState>,
    scope: &TenantScope,
    name: &str,
    value: &serde_json::Value,
) -> Result<String, String> {
    let drive = drive_of(state)?;
    let key = key(scope, name);
    let body = serde_json::to_vec_pretty(value).map_err(|error| error.to_string())?;
    drive
        .put_object(scope.bucket(), &key, body, Some("application/json"))
        .await?;
    Ok(key)
}

pub(super) async fn put_bytes(
    state: &Arc<AppState>,
    scope: &TenantScope,
    name: &str,
    bytes: Vec<u8>,
    content_type: &str,
) -> Result<String, String> {
    let drive = drive_of(state)?;
    let key = key(scope, name);
    drive
        .put_object(scope.bucket(), &key, bytes, Some(content_type))
        .await?;
    Ok(key)
}

pub(super) async fn read_json(
    state: &Arc<AppState>,
    scope: &TenantScope,
    name: &str,
) -> Result<serde_json::Value, String> {
    let drive = drive_of(state)?;
    let bytes = drive.get_object(scope.bucket(), &key(scope, name)).await?;
    serde_json::from_slice(&bytes).map_err(|error| error.to_string())
}

pub(super) async fn save_dry_run(
    state: &Arc<AppState>,
    scope: &TenantScope,
    report: &DocumentDryRunReport,
) -> Result<String, String> {
    let value = serde_json::to_value(report).map_err(|error| error.to_string())?;
    put_json(
        state,
        scope,
        &format!("reports/{}-dry-run.json", report.import_id),
        &value,
    )
    .await
}

pub(super) async fn read_dry_run(
    state: &Arc<AppState>,
    scope: &TenantScope,
    import_id: &str,
) -> Result<DocumentDryRunReport, String> {
    let value = read_json(
        state,
        scope,
        &format!("reports/{import_id}-dry-run.json"),
    )
    .await?;
    serde_json::from_value(value).map_err(|error| error.to_string())
}

pub(super) async fn save_report(
    state: &Arc<AppState>,
    scope: &TenantScope,
    import_id: &str,
    value: &serde_json::Value,
) -> Result<String, String> {
    put_json(
        state,
        scope,
        &format!("reports/{import_id}-report.json"),
        value,
    )
    .await
}

pub(super) async fn read_report(
    state: &Arc<AppState>,
    scope: &TenantScope,
    import_id: &str,
) -> Result<serde_json::Value, String> {
    read_json(state, scope, &format!("reports/{import_id}-report.json")).await
}

pub(super) async fn load_manifest(
    state: &Arc<AppState>,
    scope: &TenantScope,
) -> Result<IngestManifest, String> {
    match read_json(state, scope, "index.json").await {
        Ok(value) => Ok(serde_json::from_value(value).unwrap_or_else(|_| IngestManifest::empty())),
        Err(_) => Ok(IngestManifest::empty()),
    }
}

pub(super) async fn save_manifest(
    state: &Arc<AppState>,
    scope: &TenantScope,
    manifest: &IngestManifest,
) -> Result<(), String> {
    let value = serde_json::to_value(manifest).map_err(|error| error.to_string())?;
    put_json(state, scope, "index.json", &value).await?;
    Ok(())
}

/// List Drive keys under a safe relative prefix inside this bot's own tree.
pub(super) async fn list_prefix(
    state: &Arc<AppState>,
    scope: &TenantScope,
    relative: &str,
) -> Result<Vec<String>, String> {
    let drive = drive_of(state)?;
    let base = scope.list_prefix();
    let full = if relative.trim().is_empty() {
        base.clone()
    } else {
        format!("{base}{}", sanitize_prefix(relative)?)
    };
    let keys = drive
        .list_objects(scope.bucket(), Some(&full))
        .await
        .map_err(|error| error.to_string())?;
    let mut keys: Vec<String> = keys
        .into_iter()
        .filter(|key| is_supported_document(key))
        .filter(|key| {
            !key.strip_prefix(&base)
                .is_some_and(|relative_key| relative_key.starts_with("documents/"))
        })
        .collect();
    keys.sort();
    keys.truncate(200);
    Ok(keys)
}

pub(super) async fn read_object(
    state: &Arc<AppState>,
    scope: &TenantScope,
    full_key: &str,
) -> Result<Vec<u8>, String> {
    let drive = drive_of(state)?;
    drive.get_object(scope.bucket(), full_key).await
}

pub(super) fn sanitize_prefix(relative: &str) -> Result<String, String> {
    let trimmed = relative.trim().trim_matches('/');
    if trimmed.is_empty() {
        return Ok(String::new());
    }
    if trimmed.len() > 256
        || trimmed.contains("..")
        || trimmed.contains('\\')
        || trimmed.chars().any(char::is_control)
    {
        return Err("unsafe-prefix".to_string());
    }
    let mut cleaned = String::new();
    for segment in trimmed.split('/') {
        if segment.is_empty() || segment == "." {
            return Err("unsafe-prefix".to_string());
        }
        if !segment
            .chars()
            .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '-' | '_' | '.' | ' '))
        {
            return Err("unsafe-prefix".to_string());
        }
        if !cleaned.is_empty() {
            cleaned.push('/');
        }
        cleaned.push_str(segment);
    }
    cleaned.push('/');
    Ok(cleaned)
}

pub(super) fn is_supported_document(key: &str) -> bool {
    matches!(
        key.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str(),
        "docx" | "xlsx" | "xls" | "xlsb" | "ods" | "md" | "markdown"
    )
}

pub(super) fn relative_to_scope(scope: &TenantScope, full_key: &str) -> String {
    let prefix = scope.list_prefix();
    full_key
        .strip_prefix(&prefix)
        .unwrap_or(full_key)
        .to_string()
}
