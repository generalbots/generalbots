//! #4853 — bounded open and slide-enter event ingestion for a live share link.

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::{HeaderMap, StatusCode};
use axum::Json;
use serde::Deserialize;

use crate::analytics::config::{generate_event_id, generate_session_id, valid_opaque_id};
use crate::analytics::store::{
    fallback_event_id, record_event, EventRecord, RecordOutcome, SharedEventKind,
};
use crate::storage::DriveOps;
use crate::SlidesState;

use super::shared_link::{resolve_share_link, session_from_headers};

#[derive(Debug, Default, Deserialize)]
pub(crate) struct SharedEventBody {
    #[serde(default, rename = "type", alias = "event", alias = "event_type", alias = "eventType", alias = "kind")]
    kind: Option<String>,
    #[serde(default, alias = "sessionId")]
    session_id: Option<String>,
    #[serde(default, alias = "eventId")]
    event_id: Option<String>,
    #[serde(default, alias = "slideId")]
    slide_id: Option<String>,
    #[serde(default, alias = "slideIndex", alias = "slide_index")]
    slide_index: Option<serde_json::Value>,
    #[serde(default)]
    slide: Option<serde_json::Value>,
}

fn parse_index(value: &serde_json::Value) -> Option<usize> {
    match value {
        serde_json::Value::Number(number) => number.as_u64().map(|value| value as usize),
        serde_json::Value::String(text) => text.trim().parse::<usize>().ok(),
        _ => None,
    }
}

fn resolve_kind(
    forced: Option<SharedEventKind>,
    body: &SharedEventBody,
) -> Option<SharedEventKind> {
    if let Some(kind) = forced {
        return Some(kind);
    }
    body.kind
        .as_deref()
        .and_then(SharedEventKind::parse)
}

async fn ingest<D: DriveOps>(
    state: &Arc<SlidesState<D>>,
    token: &str,
    headers: &HeaderMap,
    body: SharedEventBody,
    forced: Option<SharedEventKind>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let Some(kind) = resolve_kind(forced, &body) else {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "invalid_event_type" })),
        ));
    };
    let resolved = resolve_share_link(state, token).await?;
    let session_id = body
        .session_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .or_else(|| session_from_headers(headers))
        .unwrap_or_else(generate_session_id);
    if !valid_opaque_id(&session_id) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "invalid_session_id" })),
        ));
    }
    let slide_index = body
        .slide_index
        .as_ref()
        .and_then(parse_index)
        .or_else(|| body.slide.as_ref().and_then(parse_index));
    let requested_slide_id = body
        .slide_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty());
    let slide_ids: Vec<String> = resolved
        .deck
        .slides
        .iter()
        .map(|slide| slide.id.clone())
        .collect();
    if kind == SharedEventKind::SlideEnter {
        if let Some(index) = slide_index {
            if index >= slide_ids.len() {
                return Err((
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": "slide_not_found" })),
                ));
            }
        }
        if let Some(slide_id) = requested_slide_id {
            if !slide_ids.iter().any(|candidate| candidate == slide_id) {
                return Err((
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": "slide_not_found" })),
                ));
            }
        }
        if slide_index.is_none() && requested_slide_id.is_none() {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "slide_required" })),
            ));
        }
    }
    let event_id = body
        .event_id
        .as_deref()
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .map(str::to_string)
        .unwrap_or_else(|| {
            if kind == SharedEventKind::SlideEnter {
                let index = slide_index.or_else(|| {
                    requested_slide_id
                        .and_then(|id| slide_ids.iter().position(|candidate| candidate == id))
                });
                fallback_event_id(kind, &session_id, index)
            } else {
                generate_event_id("open", &session_id, None)
            }
        });
    if !valid_opaque_id(&event_id) {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "invalid_event_id" })),
        ));
    }
    let record = EventRecord {
        kind,
        session_id: &session_id,
        event_id: &event_id,
        slide_id: requested_slide_id,
        slide_index,
    };
    let mut conn = state.conn.get().map_err(|error| {
        log::warn!("slides shared event pool failed: {error}");
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "Storage unavailable" })),
        )
    })?;
    let outcome = record_event(
        &mut conn,
        &resolved.deck.id,
        &resolved.owner_id,
        &slide_ids,
        &record,
    )
    .map_err(|error| {
        log::warn!("slides shared event failed: {error}");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "Activity unavailable" })),
        )
    })?;
    match outcome {
        RecordOutcome::Recorded => Ok(Json(serde_json::json!({
            "accepted": true,
            "recorded": true,
            "duplicate": false,
            "status": "recorded",
            "event_type": kind.as_str(),
        }))),
        RecordOutcome::Duplicate => Ok(Json(serde_json::json!({
            "accepted": true,
            "recorded": false,
            "duplicate": true,
            "status": "duplicate",
            "event_type": kind.as_str(),
        }))),
        RecordOutcome::MeasurementDisabled => Ok(Json(serde_json::json!({
            "accepted": false,
            "recorded": false,
            "duplicate": false,
            "status": "disabled",
            "reason": "measurement-disabled",
            "event_type": kind.as_str(),
        }))),
        RecordOutcome::Invalid(code) => Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": code })),
        )),
        RecordOutcome::SlideNotFound => Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "slide_not_found" })),
        )),
        RecordOutcome::RateLimited => Err((
            StatusCode::TOO_MANY_REQUESTS,
            Json(serde_json::json!({ "error": "rate_limited" })),
        )),
    }
}

pub async fn handle_shared_event<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    Path(token): Path<String>,
    headers: HeaderMap,
    Json(body): Json<SharedEventBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    ingest(&state, &token, &headers, body, None).await
}

pub async fn handle_shared_slide_enter<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    Path(token): Path<String>,
    headers: HeaderMap,
    Json(body): Json<SharedEventBody>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    ingest(
        &state,
        &token,
        &headers,
        body,
        Some(SharedEventKind::SlideEnter),
    )
    .await
}
