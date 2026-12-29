//! HTTP handlers for legacy document ingestion inventory/dry-run/apply/report.

use std::sync::Arc;

use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use botcore::shared::state::AppState;
use botdocs::ingest::{ingest_document, plan_documents, IngestedDocument, IngestManifest};
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
use uuid::Uuid;

use super::super::scope::TenantScope;
use super::super::{api_error, api_error_internal, handlers::requested_bot, ApiError};
use super::model::{DocumentDryRunRequest, DocumentFileInput};
use super::{apply, store};

const MAX_DOCUMENT_BYTES: usize = 16 * 1024 * 1024;
const MAX_BATCH_BYTES: usize = 32 * 1024 * 1024;

#[derive(Debug, Default, Deserialize)]
pub(super) struct DocumentQuery {
    pub(super) bot_id: Option<String>,
    pub(super) prefix: Option<String>,
    pub(super) source_prefix: Option<String>,
}

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/migration/documents/inventory", get(inventory))
        .route(
            "/api/migration/documents/dry-run",
            post(dry_run).layer(DefaultBodyLimit::max(46 * 1024 * 1024)),
        )
        .route("/api/migration/documents/:import_id/apply", post(apply_documents))
        .route("/api/migration/documents/:import_id/resume", post(resume_documents))
        .route("/api/migration/documents/:import_id/report", get(report))
        .route(
            "/api/migration/documents/kb/cleanup",
            post(super::kb_cleanup::cleanup_kb),
        )
}

async fn inventory(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<DocumentQuery>,
) -> Response {
    let scope = match TenantScope::resolve(&state, &headers, requested_bot(query.bot_id.as_ref()))
    {
        Ok(scope) => scope,
        Err(error) => return error.into_response(),
    };
    let prefix = query
        .source_prefix
        .or(query.prefix)
        .unwrap_or_default();
    match scan_drive(&state, &scope, &prefix).await {
        Ok((docs, resolved_prefix)) => {
            let manifest = store::load_manifest(&state, &scope).await.unwrap_or_else(|_| IngestManifest::empty());
            let report = plan_documents("drive-inventory", &resolved_prefix, &docs, &manifest);
            let mut value = match serde_json::to_value(&report) {
                Ok(value) => value,
                Err(error) => return api_error_internal("document inventory json", error).into_response(),
            };
            if let Some(object) = value.as_object_mut() {
                object.insert("snapshot_id".to_string(), json!(report.import_id));
                object.insert("source".to_string(), json!("drive-inventory"));
            }
            Json(value).into_response()
        }
        Err(error) => api_error(
            &botcore::i18n::locale_from_headers(&headers),
            StatusCode::BAD_REQUEST,
            &error,
        )
        .into_response(),
    }
}

async fn dry_run(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(request): Json<DocumentDryRunRequest>,
) -> Response {
    let scope = match TenantScope::resolve(&state, &headers, requested_bot(request.bot_id.as_ref()))
    {
        Ok(scope) => scope,
        Err(error) => return error.into_response(),
    };
    let mut documents: Vec<IngestedDocument> = Vec::new();
    let mut total_bytes = 0usize;
    let prefix = request
        .source_prefix
        .clone()
        .or_else(|| request.prefix.clone())
        .unwrap_or_default();
    let source = if !request.files.is_empty() || prefix.is_empty() {
        "upload"
    } else {
        "drive"
    };

    if !request.files.is_empty() {
        for file in &request.files {
            match ingest_input(file, &mut total_bytes) {
                Ok(doc) => documents.push(doc),
                Err(code) => {
                    return api_error(
                        &botcore::i18n::locale_from_headers(&headers),
                        StatusCode::BAD_REQUEST,
                        &code,
                    )
                    .into_response();
                }
            }
        }
    } else if !prefix.is_empty() {
        match scan_drive(&state, &scope, &prefix).await {
            Ok((docs, _)) => documents = docs,
            Err(code) => {
                return api_error(
                    &botcore::i18n::locale_from_headers(&headers),
                    StatusCode::BAD_REQUEST,
                    &code,
                )
                .into_response();
            }
        }
    }
    if documents.is_empty() {
        return api_error(
            &botcore::i18n::locale_from_headers(&headers),
            StatusCode::BAD_REQUEST,
            "error-file-empty",
        )
        .into_response();
    }
    let manifest = store::load_manifest(&state, &scope)
        .await
        .unwrap_or_else(|_| IngestManifest::empty());
    let report = plan_documents(source, &prefix, &documents, &manifest);
    if let Err(error) = store::save_dry_run(&state, &scope, &report).await {
        return api_error_internal("document dry-run store", error).into_response();
    }
    let value = match serde_json::to_value(&report) {
        Ok(value) => value,
        Err(error) => return api_error_internal("document dry-run json", error).into_response(),
    };
    (
        StatusCode::OK,
        Json(json!({
            "import_id": report.import_id,
            "phase": "dry-run",
            "dry_run": value,
            "job_id": report.import_id,
        })),
    )
        .into_response()
}

async fn apply_documents(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<DocumentQuery>,
    Path(import_id): Path<String>,
) -> Response {
    handle_apply(state, headers, query, import_id).await
}

async fn resume_documents(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(query): Query<DocumentQuery>,
    Path(import_id): Path<String>,
) -> Response {
    handle_apply(state, headers, query, import_id).await
}

async fn handle_apply(
    state: Arc<AppState>,
    headers: HeaderMap,
    query: DocumentQuery,
    import_id: String,
) -> Response {
    let Ok(parsed) = Uuid::parse_str(import_id.trim()) else {
        return api_error(
            &botcore::i18n::locale_from_headers(&headers),
            StatusCode::BAD_REQUEST,
            "error-http-400",
        )
        .into_response();
    };
    let scope = match TenantScope::resolve(&state, &headers, requested_bot(query.bot_id.as_ref()))
    {
        Ok(scope) => scope,
        Err(error) => return error.into_response(),
    };
    match apply::apply_report(&state, &scope, &parsed.to_string()).await {
        Ok(value) => (StatusCode::OK, Json(value)).into_response(),
        Err(error) => error.into_response(),
    }
}

async fn report(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(import_id): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let scope = match TenantScope::resolve(&state, &headers, requested_bot(params.get("bot_id")))
    {
        Ok(scope) => scope,
        Err(error) => return error.into_response(),
    };
    let Ok(parsed) = Uuid::parse_str(import_id.trim()) else {
        return api_error(
            &botcore::i18n::locale_from_headers(&headers),
            StatusCode::BAD_REQUEST,
            "error-http-400",
        )
        .into_response();
    };
    match store::read_report(&state, &scope, &parsed.to_string()).await {
        Ok(value) => (
            [
                (header::CONTENT_TYPE, "application/json; charset=utf-8".to_string()),
                (header::CACHE_CONTROL, "private, max-age=60".to_string()),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
            ],
            Json(value),
        )
            .into_response(),
        Err(_) => api_error(
            &botcore::i18n::locale_from_headers(&headers),
            StatusCode::NOT_FOUND,
            "error-http-404",
        )
        .into_response(),
    }
}

fn ingest_input(
    file: &DocumentFileInput,
    total_bytes: &mut usize,
) -> Result<IngestedDocument, String> {
    let path = safe_path(&file.path)?;
    let bytes = match (&file.content_base64, &file.text) {
        (Some(encoded), _) => decode_base64(encoded)?,
        (None, Some(text)) => text.as_bytes().to_vec(),
        (None, None) => return Err("error-file-empty".to_string()),
    };
    if bytes.is_empty() || bytes.len() > MAX_DOCUMENT_BYTES {
        return Err("error-document-too-large".to_string());
    }
    *total_bytes = total_bytes.saturating_add(bytes.len());
    if *total_bytes > MAX_BATCH_BYTES {
        return Err("error-document-too-large".to_string());
    }
    ingest_document(&path, &bytes).map_err(|error| {
        log::warn!("document ingest failed for {path}: {error}");
        "error-document-unreadable".to_string()
    })
}

fn decode_base64(encoded: &str) -> Result<Vec<u8>, String> {
    let trimmed = encoded.trim();
    base64::engine::general_purpose::STANDARD
        .decode(trimmed)
        .or_else(|_| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(trimmed))
        .map_err(|_| "error-file-name-invalid".to_string())
}

fn safe_path(raw: &str) -> Result<String, String> {
    let trimmed = raw.trim().replace('\\', "/");
    let trimmed = trimmed.trim_matches('/');
    if trimmed.is_empty()
        || trimmed.len() > 512
        || trimmed.contains("..")
        || trimmed.chars().any(char::is_control)
    {
        return Err("error-file-path-invalid".to_string());
    }
    let segments: Vec<&str> = trimmed.split('/').filter(|part| !part.is_empty()).collect();
    if segments.is_empty() || segments.iter().any(|part| *part == "." || *part == "..") {
        return Err("error-file-path-invalid".to_string());
    }
    Ok(segments.join("/"))
}

async fn scan_drive(
    state: &Arc<AppState>,
    scope: &TenantScope,
    prefix: &str,
) -> Result<(Vec<IngestedDocument>, String), String> {
    let keys = store::list_prefix(state, scope, prefix).await?;
    let mut docs = Vec::new();
    for key in keys {
        let relative = store::relative_to_scope(scope, &key);
        let bytes = match store::read_object(state, scope, &key).await {
            Ok(bytes) => bytes,
            Err(error) => {
                log::warn!("document inventory could not read {relative}: {error}");
                continue;
            }
        };
        if bytes.is_empty() || bytes.len() > MAX_DOCUMENT_BYTES {
            continue;
        }
        match ingest_document(&relative, &bytes) {
            Ok(doc) => docs.push(doc),
            Err(error) => log::warn!("document inventory skipped {relative}: {error}"),
        }
    }
    Ok((docs, prefix.to_string()))
}

/// True when the filename is one of the legacy document formats accepted by
/// the offline document ingestion pipeline (#4543).
pub fn is_legacy_document_path(path: &str) -> bool {
    matches!(
        path.rsplit('.').next().unwrap_or("").to_ascii_lowercase().as_str(),
        "docx" | "xlsx" | "xls" | "xlsb" | "ods" | "md" | "markdown"
    )
}

/// Single legacy document upload routed through the existing
/// `POST /api/migration/import` surface: returns the same dry-run shape and
/// stores the plan for apply/resume/report.
pub async fn import_single_document(
    state: &Arc<AppState>,
    scope: &TenantScope,
    path: &str,
    bytes: &[u8],
) -> Result<serde_json::Value, ApiError> {
    let safe = safe_path(path).map_err(|_| {
        api_error(
            &botcore::i18n::Locale::default(),
            StatusCode::BAD_REQUEST,
            "error-file-path-invalid",
        )
    })?;
    if bytes.is_empty() || bytes.len() > MAX_DOCUMENT_BYTES {
        return Err(api_error(
            &botcore::i18n::Locale::default(),
            StatusCode::BAD_REQUEST,
            "error-document-too-large",
        ));
    }
    let doc = ingest_document(&safe, bytes).map_err(|error| {
        log::warn!("migration import document failed for {safe}: {error}");
        api_error(
            &botcore::i18n::Locale::default(),
            StatusCode::BAD_REQUEST,
            "error-document-unreadable",
        )
    })?;
    let manifest = store::load_manifest(state, scope)
        .await
        .unwrap_or_else(|_| IngestManifest::empty());
    let report = plan_documents("upload", "", &[doc], &manifest);
    store::save_dry_run(state, scope, &report)
        .await
        .map_err(|error| api_error_internal("document dry-run store", error))?;
    let value = serde_json::to_value(&report)
        .map_err(|error| api_error_internal("document dry-run json", error))?;
    Ok(json!({
        "import_id": report.import_id,
        "phase": "dry-run",
        "job_id": report.import_id,
        "document_ingestion": true,
        "dry_run": value,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn safe_path_accepts_legacy_relative_paths_and_rejects_traversal() {
        assert_eq!(
            safe_path("Legacy Docs/Policy.Handbook.docx"),
            Ok("Legacy Docs/Policy.Handbook.docx".to_string())
        );
        assert!(safe_path("../secret.docx").is_err());
        assert!(safe_path("/absolute.md").is_ok());
        assert!(safe_path("").is_err());
        assert!(safe_path("bad\u{0007}.md").is_err());
    }

    #[test]
    fn base64_decoder_accepts_standard_and_url_safe_payloads() {
        let standard = base64::engine::general_purpose::STANDARD.encode(b"hello");
        assert_eq!(decode_base64(&standard), Ok(b"hello".to_vec()));
        let url_safe = base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(b"hello??");
        assert_eq!(decode_base64(&url_safe), Ok(b"hello??".to_vec()));
        assert!(decode_base64("not base64 !!!").is_err());
    }

    #[test]
    fn prefix_sanitizer_blocks_traversal_and_normalizes_slashes() {
        assert_eq!(
            store::sanitize_prefix("legacy/docs"),
            Ok("legacy/docs/".to_string())
        );
        assert!(store::sanitize_prefix("../other").is_err());
        assert!(store::is_supported_document("a/b/Methodology.xlsx"));
        assert!(!store::is_supported_document("a/b/notes.txt"));
    }
}
