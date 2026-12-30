//! Read handlers for email signatures (#3484).
//!
//! The list and detail views answer JSON without the delivered JPEG bytes, so a
//! row stays small and a browser only fetches the stored image when it sends.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use crate::models::{extract_user_from_session, AppState, EmailSignatureRow};
use crate::signature_list::{
    load_active_signatures, load_default_signature, load_signature_by_id,
};

fn row_json(row: &EmailSignatureRow) -> Value {
    json!({
        "id": row.id,
        "name": row.name,
        "content_html": row.content_html,
        "content_plain": row.content_plain,
        "source_svg": row.source_svg,
        "design": row.design_json,
        "account_scope": row.account_scope,
        "is_default": row.is_default.unwrap_or(false),
        "is_active": row.is_active.unwrap_or(false),
        "image_cid": row.image_cid,
        "image_alt": row.image_alt,
        "has_image": row.image_jpeg.as_ref().map(|bytes| !bytes.is_empty()).unwrap_or(false),
        "updated_at": row.updated_at,
    })
}

pub async fn list_signatures(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let user_id = match extract_user_from_session(&headers) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "Authentication required", "signatures": [] })),
            )
                .into_response()
        }
    };
    let pool = state.pool.clone();
    let loaded = tokio::task::spawn_blocking(move || load_active_signatures(&pool, user_id)).await;
    match loaded {
        Ok(Ok(rows)) => Json(json!({
            "signatures": rows.iter().map(row_json).collect::<Vec<_>>()
        }))
        .into_response(),
        Ok(Err(error)) => {
            log::warn!("Failed to list signatures: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "error": "Could not load signatures",
                    "signatures": []
                })),
            )
                .into_response()
        }
        Err(error) => {
            log::warn!("Failed to list signatures task: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "error": "Could not load signatures",
                    "signatures": []
                })),
            )
                .into_response()
        }
    }
}

pub async fn get_default_signature(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
) -> impl IntoResponse {
    let user_id = match extract_user_from_session(&headers) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "Authentication required" })),
            )
                .into_response()
        }
    };
    let pool = state.pool.clone();
    let loaded = tokio::task::spawn_blocking(move || load_default_signature(&pool, user_id)).await;
    match loaded {
        Ok(Ok(Some(row))) => Json(row_json(&row)).into_response(),
        Ok(Ok(None)) => {
            (StatusCode::NOT_FOUND, Json(json!({ "signature": null }))).into_response()
        }
        Ok(Err(error)) => {
            log::warn!("Failed to load default signature: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "error": "Could not load signatures",
                    "signature": null
                })),
            )
                .into_response()
        }
        Err(error) => {
            log::warn!("Failed to load default signature task: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "error": "Could not load signatures",
                    "signature": null
                })),
            )
                .into_response()
        }
    }
}

pub async fn get_signature(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let user_id = match extract_user_from_session(&headers) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "Authentication required" })),
            )
                .into_response()
        }
    };
    let signature_id = match Uuid::parse_str(&id) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": "Invalid signature ID" })),
            )
                .into_response()
        }
    };
    let pool = state.pool.clone();
    let loaded = tokio::task::spawn_blocking(move || {
        load_signature_by_id(&pool, user_id, signature_id)
    })
    .await;
    match loaded {
        Ok(Ok(Some(row))) => Json(row_json(&row)).into_response(),
        Ok(Ok(None)) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Signature not found" })),
        )
            .into_response(),
        Ok(Err(error)) => {
            log::warn!("Failed to load signature {signature_id}: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Could not load signature" })),
            )
                .into_response()
        }
        Err(error) => {
            log::warn!("Failed to load signature {signature_id} task: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({ "error": "Could not load signature" })),
            )
                .into_response()
        }
    }
}
