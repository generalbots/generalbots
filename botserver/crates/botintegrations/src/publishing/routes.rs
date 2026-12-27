//! HTTP exposure of the shared publishing contract.
//!
//! - `GET /api/apps/integrations/publishing/capabilities` — capability matrix
//! - `GET /api/bots/:bot/publishing/connections` — sanitized connection health
//! - `GET/POST /api/bots/:bot/publishing/outbox` — receipts + enqueue
//! - `POST /api/bots/:bot/publishing/outbox/:receipt/retry` — retry failed only

use axum::extract::{Json, Path, Query};
use axum::http::StatusCode;
use axum::response::{IntoResponse, Response};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use chrono::Utc;
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

use super::capability::{
    built_in_publishing_matrix, publishing_capabilities_response, PublishingCapabilitiesResponse,
};
use super::connection::publishing_connections;
use super::outbox::PublishOutbox;
use super::store::{append_receipt, load_entries, load_entry, load_receipts};
use super::types::{PublishError, PublishRequest, PublishStatus};
use super::validation::validate_request;
use crate::error::IntegrationError;
use crate::request::parse_bot_id;
use crate::repository;
use crate::scope::resolve_scope;

#[derive(Debug, Deserialize)]
pub struct OutboxQuery {
    pub source_id: Option<Uuid>,
    pub source_kind: Option<String>,
}

fn api_error(status: StatusCode, code: &str, message: &str) -> Response {
    (
        status,
        Json(json!({ "error": code, "message": message })),
    )
        .into_response()
}

fn publish_error_response(error: PublishError) -> Response {
    let status = match &error {
        PublishError::UnsupportedMedia { .. }
        | PublishError::ConnectionRequired { .. }
        | PublishError::MissingAsset
        | PublishError::AssetTooLarge { .. }
        | PublishError::CaptionTooLong { .. }
        | PublishError::MissingIdempotencyKey
        | PublishError::InvalidRequest(_)
        | PublishError::UnknownProvider(_) => StatusCode::UNPROCESSABLE_ENTITY,
        PublishError::IdempotencyConflict => StatusCode::CONFLICT,
        PublishError::ProviderFailure(_) => StatusCode::BAD_GATEWAY,
    };
    api_error(status, error.code(), &error.to_string())
}

fn integration_error(error: IntegrationError) -> Response {
    error.into_response()
}

fn shared_pool() -> Result<&'static botcore::shared::utils::DbPool, Response> {
    crate::db::pool().map_err(|(status, message)| {
        log::error!("publishing contract: database pool unavailable ({status}): {message}");
        api_error(
            StatusCode::SERVICE_UNAVAILABLE,
            "storage_unavailable",
            "publishing storage is unavailable",
        )
    })
}

fn parse_uuid(raw: &str, field: &str) -> Result<Uuid, Response> {
    Uuid::parse_str(raw).map_err(|_| {
        api_error(
            StatusCode::BAD_REQUEST,
            "invalid_uuid",
            &format!("{field} must be a UUID"),
        )
    })
}

/// GET /api/apps/integrations/publishing/capabilities
pub async fn publishing_capabilities(
    _user: AuthenticatedUser,
) -> Json<PublishingCapabilitiesResponse> {
    Json(publishing_capabilities_response())
}

/// GET /api/bots/:bot_id/publishing/connections
pub async fn list_publishing_connections(
    user: AuthenticatedUser,
    Path(bot_id): Path<String>,
) -> Result<Json<serde_json::Value>, Response> {
    let pool = shared_pool()?;
    let bot_uuid = parse_bot_id(&bot_id).map_err(integration_error)?;
    let scope = resolve_scope(pool, &user, bot_uuid).map_err(integration_error)?;
    let mut conn = pool.get().map_err(|error| integration_error(IntegrationError::from(error)))?;
    let rows = repository::list(&mut conn, &scope, false).map_err(integration_error)?;
    let records = rows.into_iter().map(|row| row.into_record()).collect();
    let matrix = built_in_publishing_matrix();
    let items = publishing_connections(records, &matrix, Utc::now());
    Ok(Json(json!({
        "contract_version": 1,
        "items": items,
    })))
}

/// GET /api/bots/:bot_id/publishing/outbox
pub async fn get_outbox(
    user: AuthenticatedUser,
    Path(bot_id): Path<String>,
    Query(query): Query<OutboxQuery>,
) -> Result<Json<serde_json::Value>, Response> {
    let pool = shared_pool()?;
    let bot_uuid = parse_bot_id(&bot_id).map_err(integration_error)?;
    let scope = resolve_scope(pool, &user, bot_uuid).map_err(integration_error)?;
    let mut conn = pool.get().map_err(|error| integration_error(IntegrationError::from(error)))?;
    let items = load_receipts(
        &mut conn,
        &scope,
        query.source_id,
        query.source_kind.as_deref(),
    )
    .map_err(integration_error)?;
    Ok(Json(json!({
        "contract_version": 1,
        "items": items,
    })))
}

fn deterministic_result(
    outbox: &mut PublishOutbox,
    id: Uuid,
    destination: &str,
    now: chrono::DateTime<Utc>,
) -> Result<(), Response> {
    outbox
        .begin_attempt(id, now)
        .map_err(publish_error_response)?;
    let attempts = outbox
        .get(id)
        .map(|entry| entry.receipt.attempts)
        .unwrap_or(0);
    let fail_first = destination == "deterministic-flaky" && attempts <= 1;
    if fail_first {
        outbox
            .fail(id, "simulated provider failure".to_string(), now)
            .map_err(publish_error_response)?;
    } else {
        outbox
            .complete(
                id,
                format!("double:{id}"),
                Some(format!("https://double.invalid/{id}")),
                now,
            )
            .map_err(publish_error_response)?;
    }
    Ok(())
}

/// POST /api/bots/:bot_id/publishing/outbox
pub async fn enqueue_publish(
    user: AuthenticatedUser,
    Path(bot_id): Path<String>,
    Json(request): Json<PublishRequest>,
) -> Result<Json<serde_json::Value>, Response> {
    let pool = shared_pool()?;
    let bot_uuid = parse_bot_id(&bot_id).map_err(integration_error)?;
    let scope = resolve_scope(pool, &user, bot_uuid).map_err(integration_error)?;
    let matrix = built_in_publishing_matrix();
    let capability = validate_request(&matrix, &request)
        .map_err(publish_error_response)?
        .clone();
    let now = Utc::now();
    let mut conn = pool.get().map_err(|error| integration_error(IntegrationError::from(error)))?;
    let connection_id = if capability.requires_connection {
        let row = repository::find_active_by_provider(
            &mut conn,
            &scope,
            request.destination.as_str(),
        )
        .map_err(integration_error)?
        .ok_or_else(|| {
            publish_error_response(PublishError::ConnectionRequired {
                destination: request.destination.to_string(),
            })
        })?;
        if row.expires_at.map(|expiry| expiry <= now).unwrap_or(false) {
            return Err(api_error(
                StatusCode::CONFLICT,
                "connection_expired",
                "the publishing connection expired; reconnect it in Integrations",
            ));
        }
        Some(row.id)
    } else {
        None
    };

    let existing = load_entries(&mut conn, &scope, Some(request.source_id))
        .map_err(integration_error)?;
    if let Some(previous) = existing
        .into_iter()
        .find(|entry| entry.receipt.matches_idempotency(&request))
    {
        if previous.receipt.content_fingerprint != request.content_fingerprint() {
            return Err(publish_error_response(PublishError::IdempotencyConflict));
        }
        let queued = previous.receipt.status == PublishStatus::Queued;
        return Ok(Json(json!({
            "receipt": previous.receipt,
            "deduped": true,
            "queued": queued,
        })));
    }

    let mut outbox = PublishOutbox::new();
    let mut entry = outbox
        .enqueue(request.clone(), now)
        .map_err(publish_error_response)?;
    outbox
        .set_connection(entry.id(), connection_id)
        .map_err(publish_error_response)?;
    entry = outbox
        .get(entry.id())
        .cloned()
        .ok_or_else(|| publish_error_response(PublishError::MissingAsset))?;
    if capability.is_offline_double() {
        deterministic_result(&mut outbox, entry.id(), request.destination.as_str(), now)?;
        entry = outbox
            .get(entry.id())
            .cloned()
            .ok_or_else(|| publish_error_response(PublishError::MissingAsset))?;
    }
    let queued = entry.receipt.status == PublishStatus::Queued;
    append_receipt(&mut conn, &scope, &entry).map_err(integration_error)?;
    Ok(Json(json!({
        "receipt": entry.receipt,
        "deduped": false,
        "queued": queued,
    })))
}

/// POST /api/bots/:bot_id/publishing/outbox/:receipt_id/retry
pub async fn retry_publish(
    user: AuthenticatedUser,
    Path((bot_id, receipt_id)): Path<(String, String)>,
) -> Result<Json<serde_json::Value>, Response> {
    let pool = shared_pool()?;
    let bot_uuid = parse_bot_id(&bot_id).map_err(integration_error)?;
    let receipt_uuid = parse_uuid(&receipt_id, "receipt_id")?;
    let scope = resolve_scope(pool, &user, bot_uuid).map_err(integration_error)?;
    let matrix = built_in_publishing_matrix();
    let now = Utc::now();
    let mut conn = pool.get().map_err(|error| integration_error(IntegrationError::from(error)))?;
    let mut entry = load_entry(&mut conn, &scope, receipt_uuid)
        .map_err(integration_error)?
        .ok_or_else(|| {
            api_error(
                StatusCode::NOT_FOUND,
                "receipt_not_found",
                "publishing receipt was not found",
            )
        })?;
    if entry.receipt.status != PublishStatus::Failed {
        return Err(api_error(
            StatusCode::CONFLICT,
            "receipt_not_failed",
            "only failed receipts can be retried; published destinations are untouched",
        ));
    }
    let destination = entry.receipt.destination.to_string();
    let capability = matrix
        .capability(entry.receipt.destination.as_str())
        .cloned()
        .ok_or_else(|| {
            publish_error_response(PublishError::UnknownProvider(destination.clone()))
        })?;
    if capability.requires_connection {
        let row = repository::find_active_by_provider(
            &mut conn,
            &scope,
            entry.receipt.destination.as_str(),
        )
        .map_err(integration_error)?
        .ok_or_else(|| {
            publish_error_response(PublishError::ConnectionRequired {
                destination: entry.receipt.destination.to_string(),
            })
        })?;
        entry.receipt.connection_id = Some(row.id);
    }

    let mut outbox = PublishOutbox::new();
    outbox.hydrate(entry);
    outbox
        .retry_entry(receipt_uuid, now)
        .map_err(publish_error_response)?;
    if capability.is_offline_double() {
        deterministic_result(&mut outbox, receipt_uuid, destination.as_str(), now)?;
    }
    let updated = outbox
        .get(receipt_uuid)
        .cloned()
        .ok_or_else(|| {
            api_error(
                StatusCode::INTERNAL_SERVER_ERROR,
                "retry_failed",
                "publishing retry could not be recorded",
            )
        })?;
    let queued = updated.receipt.status == PublishStatus::Queued;
    append_receipt(&mut conn, &scope, &updated).map_err(integration_error)?;
    Ok(Json(json!({
        "receipt": updated.receipt,
        "queued": queued,
    })))
}
