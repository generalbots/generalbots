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
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text, Uuid as DieselUuid, Varchar};
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use crate::models::{extract_user_from_session, AppState, EmailSignatureRow};

/// Columns every reader selects; the delivered bytes stay out of list views.
const SIGNATURE_SELECT: &str =
    "SELECT id, user_id, bot_id, name, content_html, content_plain, is_default, is_active, \
     created_at, updated_at, source_svg, design_json, account_scope, image_cid, image_alt, image_jpeg";

fn strip_html_tags(html: &str) -> String {
    let text = html
        .replace("&nbsp;", " ")
        .replace("&amp;", "&")
        .replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&#39;", "'");
    let text = text
        .replace("<br>", "\n")
        .replace("<br/>", "\n")
        .replace("<br />", "\n")
        .replace("</p>", "\n")
        .replace("</div>", "\n")
        .replace("</li>", "\n");
    let mut result = String::with_capacity(text.len());
    let mut in_tag = false;
    for character in text.chars() {
        match character {
            '<' => in_tag = true,
            '>' => in_tag = false,
            _ if !in_tag => result.push(character),
            _ => {}
        }
    }
    let mut cleaned = String::new();
    let mut prev_newline = false;
    for character in result.chars() {
        if character == '\n' {
            if !prev_newline {
                cleaned.push(character);
            }
            prev_newline = true;
        } else {
            cleaned.push(character);
            prev_newline = false;
        }
    }
    cleaned.trim().to_string()
}

fn row_json(row: &EmailSignatureRow) -> Value {
    json!({
        "id": row.id,
        "name": row.name,
        "content_html": row.content_html,
        "content_plain": row.content_plain,
        "source_svg": row.source_svg,
        "design": row.design_json,
        "account_scope": row.account_scope,
        "is_default": row.is_default,
        "is_active": row.is_active,
        "image_cid": row.image_cid,
        "image_alt": row.image_alt,
        "has_image": row.image_jpeg.as_ref().map(|bytes| !bytes.is_empty()).unwrap_or(false),
        "updated_at": row.updated_at,
    })
}

fn design_error(error: &DesignError) -> (StatusCode, Json<Value>) {
    let code = error.0.clone();
    let fallback = if code.starts_with("signature-image-") {
        "The signature image could not be accepted."
    } else if code.starts_with("signature-source-") {
        "The signature source contains unsupported or external content."
    } else {
        "The signature design is not valid."
    };
    (
        StatusCode::BAD_REQUEST,
        Json(json!({
            "success": false,
            "error_code": code,
            "error": fallback,
        })),
    )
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
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            return Json(json!({
                "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                    &error, "botemail::handlers::signatures", None),
                "signatures": []
            }))
            .into_response()
        }
    };
    let query = format!(
        "{SIGNATURE_SELECT} WHERE user_id = $1 AND is_active = true \
         ORDER BY is_default DESC, name ASC"
    );
    let result: Result<Vec<EmailSignatureRow>, _> = diesel::sql_query(query)
        .bind::<DieselUuid, _>(user_id)
        .load(&mut conn);
    match result {
        Ok(rows) => Json(json!({
            "signatures": rows.iter().map(row_json).collect::<Vec<_>>()
        }))
        .into_response(),
        Err(error) => {
            log::warn!("Failed to list signatures: {error}");
            Json(json!({ "signatures": [] })).into_response()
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
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                        &error, "botemail::handlers::signatures", None)
                })),
            )
                .into_response()
        }
    };
    let query = format!(
        "{SIGNATURE_SELECT} WHERE user_id = $1 AND is_default = true AND is_active = true \
         ORDER BY updated_at DESC LIMIT 1"
    );
    let result: Result<EmailSignatureRow, _> = diesel::sql_query(query)
        .bind::<DieselUuid, _>(user_id)
        .get_result(&mut conn);
    match result {
        Ok(row) => Json(row_json(&row)).into_response(),
        Err(_) => (StatusCode::NOT_FOUND, Json(json!({ "signature": null }))).into_response(),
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
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                        &error, "botemail::handlers::signatures", None)
                })),
            )
                .into_response()
        }
    };
    let query = format!("{SIGNATURE_SELECT} WHERE id = $1 AND user_id = $2");
    let result: Result<EmailSignatureRow, _> = diesel::sql_query(query)
        .bind::<DieselUuid, _>(signature_id)
        .bind::<DieselUuid, _>(user_id)
        .get_result(&mut conn);
    match result {
        Ok(row) => Json(row_json(&row)).into_response(),
        Err(_) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "error": "Signature not found" })),
        )
            .into_response(),
    }
}

