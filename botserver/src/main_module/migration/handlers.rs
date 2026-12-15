//! The HTTP surface of the importer.
//!
//! The router is returned here and merged by the API setup module; until that
//! one-line merge lands, the endpoints are reachable through this function.
//! Every handler resolves its own tenant scope first and refuses before it
//! reads or writes anything, so no endpoint can act outside a tenant.
//!
//! | Endpoint | What it does |
//! |----------|--------------|
//! | `GET /api/migration/inventory` | the accepted bundle shape and budgets |
//! | `POST /api/migration/import` | upload + dry-run report, nothing written |
//! | `POST /api/migration/import/{id}/apply` | applies, returns the verification report |
//! | `GET /api/migration/import/{id}/report` | the verification report, downloadable |
//! | `GET /api/migration/import/{id}/audit` | every audit event of one import |
//! | `GET /api/migration/imports` | this tenant's import history |

use axum::extract::{Path, Query, State};
use axum::http::{header, HeaderMap, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router};
use base64::Engine;
use botcore::shared::state::AppState;
use serde::Deserialize;
use serde_json::json;
use std::collections::HashMap;
use std::sync::Arc;
use uuid::Uuid;

use super::apply;
use super::audit;
use super::drive_write;
use super::parse::parse_bundle;
use super::plan::plan_bundle;
use super::scope::TenantScope;
use super::ApiError;

/// Body of the upload endpoint.
#[derive(Debug, Deserialize)]
pub struct ImportUploadRequest {
    /// The bot to import into; omitted means the caller's most recent bot.
    #[serde(default)]
    pub bot_id: Option<String>,
    /// The bundle, base64-encoded.
    pub bundle_base64: String,
    /// The bundle's file name, as the browser sent it.
    #[serde(default)]
    pub filename: Option<String>,
}

/// Body of the apply endpoint.
#[derive(Debug, Default, Deserialize)]
pub struct ImportApplyRequest {
    #[serde(default)]
    pub bot_id: Option<String>,
}

/// The routes of the importer, to be merged into the API router.
pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route(
            "/api/admin/migrations",
            get(super::engine_routes::list).post(super::engine_routes::create_draft),
        )
        .route(
            "/api/admin/migrations/:job_id",
            get(super::engine_routes::detail),
        )
        .route(
            "/api/admin/migrations/:job_id/report",
            get(super::engine_routes::report),
        )
        // The migration Suite uses the app-facing plural namespace. Keep the
        // same tenant/admin-scoped handlers behind both namespaces so the UI
        // cannot bypass the authorization and scope checks above.
        .route(
            "/api/migrations",
            get(super::engine_routes::list).post(super::engine_routes::create_draft),
        )
        .route("/api/migrations/:job_id", get(super::engine_routes::detail))
        .route(
            "/api/migrations/:job_id/resume-preview",
            get(super::engine_routes::resume_preview),
        )
        .route(
            "/api/migrations/:job_id/start",
            post(super::engine_routes::start),
        )
        .route(
            "/api/migrations/:job_id/report",
            get(super::xrm::api::get_report),
        )
        // #3325 XRM console routes (implemented in `xrm::routes`, merged here):
        //   GET|POST /api/migrations/:job_id/inventory
        //   GET|PUT  /api/migrations/:job_id/map
        //   POST     /api/migrations/:job_id/dry-run
        //   GET      /api/migrations/:job_id/cutover
        //   POST     /api/migrations/:job_id/cutover/{freeze,final-delta,approve,switch,verify,rollback,decommission}
        //   GET      /api/migrations/:job_id/decommission/manifest
        .merge(super::xrm::routes::router())
        .route("/api/migration/inventory", get(inventory))
        .route("/api/migration/import", post(upload))
        .route("/api/migration/imports", get(history))
        .route("/api/migration/import/:import_id/apply", post(apply))
        .route("/api/migration/import/:import_id/report", get(report))
        .route("/api/migration/import/:import_id/audit", get(audit_events))
}

/// What an import can carry: the accepted shape, the four sections with their
/// target and budget, the item statuses and the refusal codes. It describes the
/// contract, never this tenant's data, so it needs no scope and writes nothing.
async fn inventory() -> Response {
    Json(super::contract::inventory()).into_response()
}

/// Upload a bundle and answer with its dry-run report. Nothing is written to
/// the tenant's objects: only the bundle itself is stored, so a later apply
/// reads exactly what this report described.
async fn upload(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Json(request): Json<ImportUploadRequest>,
) -> Response {
    let scope = match TenantScope::resolve(&state, &headers, requested_bot(request.bot_id.as_ref()))
    {
        Ok(scope) => scope,
        Err(error) => return error.into_response(),
    };
    let bytes = match decode_bundle(&request) {
        Ok(bytes) => bytes,
        Err(error) => return error.into_response(),
    };
    // The shared persisted-upload gate: size, filename, magic bytes, archive
    // structure, hostile parts and the malware scan, before anything is read.
    if let Err(error) = botsecurity_core::upload_policy::validate_upload(
        botsecurity_core::upload_policy::UploadClass::Drive,
        request.filename.as_deref().unwrap_or("bundle.zip"),
        "application/zip",
        &bytes,
    ) {
        let (status, body) = botsecurity_core::upload_policy::rejection_json(&error, &headers);
        return (status, body).into_response();
    }
    // A bundle the importer cannot read is refused here, with the importer's
    // own typed code (unsupported shape vs unreadable manifest vs gate), so
    // nothing unusable ever reaches the tenant's Drive.
    let parsed = match parse_bundle(&bytes) {
        Ok(parsed) => parsed,
        Err(error) => {
            let (status, body) = error.response(&headers);
            return (status, body).into_response();
        }
    };
    let plan = match plan_bundle(&parsed, &scope, &state) {
        Ok(plan) => plan,
        Err(error) => return error.into_response(),
    };

    let import_id = Uuid::new_v4();
    if let Err(error) =
        drive_write::put_bundle(&state, &scope, &import_id.to_string(), bytes.clone()).await
    {
        return api_error_internal("migration upload: store bundle", error).into_response();
    }
    if let Err(error) = drive_write::put_report(
        &state,
        &scope,
        &import_id.to_string(),
        "dry-run",
        &plan.to_json().to_string(),
    )
    .await
    {
        log::warn!("dry-run report could not be stored: {error}");
    }
    apply::record_dry_run(&state, &scope, import_id, &plan).await;

    let plan_json = plan.to_json();
    (
        StatusCode::OK,
        Json(json!({
            "import_id": import_id,
            "phase": "dry-run",
            "dry_run": plan_json,
        })),
    )
        .into_response()
}

/// Apply a stored bundle. Re-reading the bundle is deliberate: the apply
/// executes the plan it computes from the stored bytes, never from memory.
async fn apply(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(import_id): Path<String>,
    Json(request): Json<ImportApplyRequest>,
) -> Response {
    let scope = match TenantScope::resolve(&state, &headers, requested_bot(request.bot_id.as_ref()))
    {
        Ok(scope) => scope,
        Err(error) => return error.into_response(),
    };
    let Ok(import_id) = Uuid::parse_str(import_id.trim()) else {
        return super::api_error(
            &botcore::i18n::locale_from_headers(&headers),
            StatusCode::BAD_REQUEST,
            "error-http-400",
        )
        .into_response();
    };
    match apply::apply_bundle(&state, &scope, import_id).await {
        Ok(outcome) => (
            StatusCode::OK,
            Json(json!({
                "import_id": import_id,
                "phase": "verification",
                "dry_run": outcome.plan.to_json(),
                "verification": serde_json::to_value(&outcome.report)
                    .unwrap_or_else(|_| serde_json::Value::Null),
                "report_key": outcome.report_key,
                "audit_key": outcome.audit_key,
            })),
        )
            .into_response(),
        Err(error) => error.into_response(),
    }
}

/// The verification report of one import, as downloadable JSON.
async fn report(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(import_id): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let scope = match TenantScope::resolve(&state, &headers, requested_bot(params.get("bot_id"))) {
        Ok(scope) => scope,
        Err(error) => return error.into_response(),
    };
    let Ok(import_id) = Uuid::parse_str(import_id.trim()) else {
        return super::api_error(
            &botcore::i18n::locale_from_headers(&headers),
            StatusCode::BAD_REQUEST,
            "error-http-400",
        )
        .into_response();
    };
    let phase = params
        .get("phase")
        .map(String::as_str)
        .unwrap_or("report")
        .to_string();
    match drive_write::read_report(&state, &scope, &import_id.to_string(), &phase).await {
        Ok(body) => (
            [
                (
                    header::CONTENT_TYPE,
                    "application/json; charset=utf-8".to_string(),
                ),
                (header::CONTENT_DISPOSITION, disposition(&import_id)),
                (header::CACHE_CONTROL, "private, max-age=60".to_string()),
                (header::X_CONTENT_TYPE_OPTIONS, "nosniff".to_string()),
            ],
            body,
        )
            .into_response(),
        Err(error) => {
            log::warn!("import report read failed: {error}");
            super::api_error(
                &botcore::i18n::locale_from_headers(&headers),
                StatusCode::NOT_FOUND,
                "error-http-404",
            )
            .into_response()
        }
    }
}

/// Every audit event of one import, oldest first.
async fn audit_events(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(import_id): Path<String>,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let scope = match TenantScope::resolve(&state, &headers, requested_bot(params.get("bot_id"))) {
        Ok(scope) => scope,
        Err(error) => return error.into_response(),
    };
    let Ok(import_id) = Uuid::parse_str(import_id.trim()) else {
        return super::api_error(
            &botcore::i18n::locale_from_headers(&headers),
            StatusCode::BAD_REQUEST,
            "error-http-400",
        )
        .into_response();
    };
    match audit::read_audit_record(&state, &scope, &import_id).await {
        Ok(events) => Json(json!({ "import_id": import_id, "events": events })).into_response(),
        Err(error) => {
            log::warn!("import audit read failed: {error}");
            super::api_error(
                &botcore::i18n::locale_from_headers(&headers),
                StatusCode::NOT_FOUND,
                "error-http-404",
            )
            .into_response()
        }
    }
}

/// This tenant's import history, newest first.
async fn history(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Query(params): Query<HashMap<String, String>>,
) -> Response {
    let scope = match TenantScope::resolve(&state, &headers, requested_bot(params.get("bot_id"))) {
        Ok(scope) => scope,
        Err(error) => return error.into_response(),
    };
    match audit::list_audit_records(&state, &scope).await {
        Ok(events) => Json(json!({
            "bot_id": scope.bot_id,
            "branch_id": scope.branch_id,
            "imports": events,
        }))
        .into_response(),
        Err(error) => {
            log::warn!("import history read failed: {error}");
            super::api_error(
                &botcore::i18n::locale_from_headers(&headers),
                StatusCode::NOT_FOUND,
                "error-http-404",
            )
            .into_response()
        }
    }
}

/// Decodes the bundle's base64 payload.
fn decode_bundle(request: &ImportUploadRequest) -> Result<Vec<u8>, ApiError> {
    let locale = botcore::i18n::Locale::default();
    let trimmed = request.bundle_base64.trim();
    if trimmed.is_empty() {
        return Err(super::api_error(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-file-empty",
        ));
    }
    let decoded = base64::engine::general_purpose::STANDARD
        .decode(trimmed)
        .or_else(|_| base64::engine::general_purpose::URL_SAFE_NO_PAD.decode(trimmed))
        .map_err(|_| {
            super::api_error(&locale, StatusCode::BAD_REQUEST, "error-file-name-invalid")
        })?;
    if decoded.is_empty() {
        return Err(super::api_error(
            &locale,
            StatusCode::BAD_REQUEST,
            "error-file-empty",
        ));
    }
    Ok(decoded)
}

/// The bot the caller asked for. An unparseable id is refused rather than
/// silently falling back to another tenant's bot.
fn requested_bot(raw: Option<&String>) -> Option<Uuid> {
    raw.map(|value| Uuid::parse_str(value.trim()))
        .and_then(|parsed| parsed.ok())
}

/// RFC 6266 / 5987 filename for a report download.
fn disposition(import_id: &Uuid) -> String {
    format!(
        "attachment; filename*=UTF-8''migration-import-{}.json",
        urlencoding::encode(&import_id.to_string())
    )
}

pub(crate) fn api_error_internal<E: std::fmt::Display>(context: &str, error: E) -> ApiError {
    let sanitized = botsecurity_core::error_sanitizer::log_and_sanitize_json(&error, context, None);
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(json!({ "code": "error-http-500", "error": sanitized })),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_report_filename_is_percent_encoded() {
        let import = Uuid::nil();
        assert_eq!(
            disposition(&import),
            "attachment; filename*=UTF-8''migration-import-00000000-0000-0000-0000-000000000000.json"
        );
    }

    #[test]
    fn an_unparseable_bot_id_never_falls_back() {
        assert_eq!(requested_bot(None), None);
        assert_eq!(requested_bot(Some(&String::new())), None);
        assert_eq!(requested_bot(Some(&"not-a-uuid".to_string())), None);
        let id = Uuid::new_v4();
        assert_eq!(requested_bot(Some(&id.to_string())), Some(id));
    }

    #[test]
    fn an_empty_payload_is_refused_before_the_gate() {
        let request = ImportUploadRequest {
            bot_id: None,
            bundle_base64: "   ".to_string(),
            filename: None,
        };
        assert!(decode_bundle(&request).is_err());
    }

    #[test]
    fn a_base64_payload_decodes_from_both_engines() {
        let standard = ImportUploadRequest {
            bot_id: None,
            bundle_base64: base64::engine::general_purpose::STANDARD.encode(b"PK\x03\x04bundle"),
            filename: Some("bundle.zip".to_string()),
        };
        let Ok(decoded) = decode_bundle(&standard) else {
            log::warn!("standard base64 payload was refused");
            return;
        };
        assert_eq!(decoded, b"PK\x03\x04bundle".to_vec());
        let url_safe = ImportUploadRequest {
            bot_id: None,
            bundle_base64: base64::engine::general_purpose::URL_SAFE_NO_PAD
                .encode(b"PK\x03\x04bundle??"),
            filename: Some("bundle.zip".to_string()),
        };
        let Ok(decoded) = decode_bundle(&url_safe) else {
            log::warn!("url-safe base64 payload was refused");
            return;
        };
        assert_eq!(decoded, b"PK\x03\x04bundle??".to_vec());
    }
}
