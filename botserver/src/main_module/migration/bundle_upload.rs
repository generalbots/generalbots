//! Store and review a ZIP bundle before the operator can start its worker.

use std::sync::Arc;

use axum::{Extension, Json, extract::State, http::{HeaderMap, StatusCode}};
use axum::response::{IntoResponse, Response};
use botcore::shared::state::AppState;
use serde_json::json;
use uuid::Uuid;

use crate::security::auth_api::types::AuthenticatedUser;

use super::{apply, drive_write, engine_routes::JobQuery, handlers::{
    ImportUploadRequest, api_error_internal, decode_bundle, requested_bot,
}, parse::parse_bundle, plan::plan_bundle, scope::TenantScope};

pub(super) async fn upload(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    user: Option<Extension<AuthenticatedUser>>,
    Json(request): Json<ImportUploadRequest>,
) -> Response {
    let bot_id = requested_bot(request.bot_id.as_ref());
    let resolved = if request.resumable {
        let Some(Extension(user)) = user else {
            return super::api_error(&botcore::i18n::locale_from_headers(&headers),
                StatusCode::FORBIDDEN, "error-permission-denied").into_response();
        };
        super::engine_routes::scope(&state, &headers, &user, &JobQuery { bot_id, limit: None, offset: None })
    } else {
        TenantScope::resolve(&state, &headers, bot_id)
    };
    let scope = match resolved {
        Ok(scope) => scope,
        Err(error) => return error.into_response(),
    };
    let bytes = match decode_bundle(&request) {
        Ok(bytes) => bytes,
        Err(error) => return error.into_response(),
    };
    #[cfg(feature = "docs")]
    if let Some(filename) = request.filename.as_deref() {
        if super::documents::is_legacy_document_path(filename) {
            return match super::documents::import_single_document(&state, &scope, filename, &bytes)
                .await
            {
                Ok(value) => (StatusCode::OK, Json(value)).into_response(),
                Err(error) => error.into_response(),
            };
        }
    }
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
        drive_write::put_bundle(&state, &scope, &import_id.to_string(), bytes).await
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
    if request.resumable {
        if let Err(error) = super::bundle_worker::register(&state, &scope, import_id, &plan) {
            return error.into_response();
        }
    }
    apply::record_dry_run(&state, &scope, import_id, &plan).await;

    let plan_json = plan.to_json();
    (
        StatusCode::OK,
        Json(json!({
            "import_id": import_id,
            "phase": "dry-run",
            "job_id": request.resumable.then_some(import_id),
            "dry_run": plan_json,
        })),
    )
        .into_response()
}
