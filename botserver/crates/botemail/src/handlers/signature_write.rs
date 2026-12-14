//! Write handlers for email signatures (#3484).
//!
//! Every save re-sanitises the editable source, the guided design and the
//! bounded JPEG, then stores the delivered output separately.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    Json,
};
use base64::{engine::general_purpose::STANDARD, Engine as _};
use diesel::prelude::*;
use diesel::sql_types::{Bool, Nullable, Text, Uuid as DieselUuid, Varchar};
use serde_json::{json, Value};
use std::sync::Arc;
use uuid::Uuid;

use super::signature_payload::{design_error, prepare, sanitize_scope, SignaturePayload};
use crate::models::{extract_user_from_session, AppState};
use crate::signature_delivery::clear_other_defaults;
use crate::signature_design::{prepare_jpeg, sanitize_design, sanitize_svg};
use crate::types::{CreateSignatureRequest, RenderSignatureRequest, UpdateSignatureRequest};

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

pub async fn create_signature(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Json(payload): Json<CreateSignatureRequest>,
) -> impl IntoResponse {
    let user_id = match extract_user_from_session(&headers) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "success": false, "error": "Authentication required" })),
            )
                .into_response()
        }
    };
    let name = payload.name.trim().to_string();
    if name.is_empty() || name.chars().count() > 100 {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({ "success": false, "error": "A signature name of up to 100 characters is required." })),
        )
            .into_response();
    }
    let prepared = match prepare(&SignaturePayload {
        source_svg: payload.source_svg.as_deref(),
        design: payload.design.as_ref(),
        account_scope: payload.account_scope.as_ref(),
        content_html: Some(payload.content_html.as_str()),
        content_plain: payload.content_plain.as_deref(),
        image_jpeg_base64: payload.image_jpeg_base64.as_deref(),
        image_background: payload.image_background.as_deref(),
        image_alt: payload.image_alt.as_deref(),
    }) {
        Ok(prepared) => prepared,
        Err(error) => return design_error(&error).into_response(),
    };
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "success": false,
                    "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                        &error, "botemail::handlers::signatures", None)
                })),
            )
                .into_response()
        }
    };
    let new_id = Uuid::new_v4();
    if payload.is_default && !clear_other_defaults(&mut conn, user_id, None) {
        log::warn!("Signature {new_id}: could not clear the previous default");
    }
    let result = diesel::sql_query(
        "INSERT INTO email_signatures \
         (id, user_id, branch_id, name, content_html, content_plain, is_default, is_active, \
          created_at, updated_at, source_svg, design_json, account_scope, image_cid, image_alt, image_jpeg) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, true, NOW(), NOW(), $8, $9, $10, $11, $12, $13)",
    )
    .bind::<DieselUuid, _>(new_id)
    .bind::<DieselUuid, _>(user_id)
    .bind::<DieselUuid, _>(Uuid::nil())
    .bind::<Varchar, _>(&name)
    .bind::<Text, _>(&prepared.content_html)
    .bind::<Text, _>(&prepared.content_plain)
    .bind::<Bool, _>(payload.is_default)
    .bind::<Text, _>(&prepared.source_svg)
    .bind::<diesel::sql_types::Jsonb, _>(&prepared.design_json)
    .bind::<diesel::sql_types::Jsonb, _>(&prepared.account_scope)
    .bind::<Nullable<Text>, _>(prepared.image_cid.as_deref())
    .bind::<Nullable<Text>, _>(prepared.image_alt.as_deref())
    .bind::<Nullable<diesel::sql_types::Binary>, _>(prepared.image_jpeg.as_deref())
    .execute(&mut conn);
    match result {
        Ok(_) => Json(json!({
            "success": true,
            "id": new_id,
            "name": name,
            "image_cid": prepared.image_cid,
            "has_image": prepared.image_jpeg.is_some(),
        }))
        .into_response(),
        Err(error) => {
            log::warn!("Failed to create signature: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "success": false,
                    "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                        &error, "botemail::handlers::signatures", None)
                })),
            )
                .into_response()
        }
    }
}

pub async fn update_signature(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Path(id): Path<String>,
    Json(payload): Json<UpdateSignatureRequest>,
) -> impl IntoResponse {
    let user_id = match extract_user_from_session(&headers) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "success": false, "error": "Authentication required" })),
            )
                .into_response()
        }
    };
    let signature_id = match Uuid::parse_str(&id) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "success": false, "error": "Invalid signature ID" })),
            )
                .into_response()
        }
    };
    let content_changed = payload.content_html.is_some()
        || payload.content_plain.is_some()
        || payload.source_svg.is_some()
        || payload.design.is_some()
        || payload.image_jpeg_base64.is_some();
    let prepared = if content_changed {
        match prepare(&SignaturePayload {
            source_svg: payload.source_svg.as_deref(),
            design: payload.design.as_ref(),
            account_scope: payload.account_scope.as_ref(),
            content_html: payload.content_html.as_deref(),
            content_plain: payload.content_plain.as_deref(),
            image_jpeg_base64: payload.image_jpeg_base64.as_deref(),
            image_background: payload.image_background.as_deref(),
            image_alt: payload.image_alt.as_deref(),
        }) {
            Ok(prepared) => Some(prepared),
            Err(error) => return design_error(&error).into_response(),
        }
    } else {
        None
    };
    let name = payload.name.as_ref().map(|value| value.trim().to_string());
    if let Some(candidate) = name.as_ref() {
        if candidate.is_empty() || candidate.chars().count() > 100 {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "success": false, "error": "A signature name of up to 100 characters is required." })),
            )
                .into_response();
        }
    }
    let mut conn = match state.pool.get() {
        Ok(conn) => conn,
        Err(error) => {
            return (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "success": false,
                    "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                        &error, "botemail::handlers::signatures", None)
                })),
            )
                .into_response()
        }
    };
    if payload.is_default == Some(true)
        && !clear_other_defaults(&mut conn, user_id, Some(signature_id))
    {
        log::warn!("Signature {signature_id}: could not clear the previous default");
    }
    let prepared_scope = prepared
        .as_ref()
        .map(|item| sanitize_scope(Some(&item.account_scope)));
    let result = diesel::sql_query(
        "UPDATE email_signatures SET \
         name = COALESCE($3, name), \
         content_html = COALESCE($4, content_html), \
         content_plain = COALESCE($5, content_plain), \
         source_svg = COALESCE($6, source_svg), \
         design_json = COALESCE($7, design_json), \
         account_scope = COALESCE($8, account_scope), \
         image_cid = COALESCE($9, image_cid), \
         image_alt = COALESCE($10, image_alt), \
         image_jpeg = COALESCE($11, image_jpeg), \
         is_default = COALESCE($12, is_default), \
         is_active = COALESCE($13, is_active), \
         updated_at = NOW() \
         WHERE id = $1 AND user_id = $2",
    )
    .bind::<DieselUuid, _>(signature_id)
    .bind::<DieselUuid, _>(user_id)
    .bind::<Nullable<Varchar>, _>(name.as_deref())
    .bind::<Nullable<Text>, _>(prepared.as_ref().map(|item| item.content_html.as_str()))
    .bind::<Nullable<Text>, _>(prepared.as_ref().map(|item| item.content_plain.as_str()))
    .bind::<Nullable<Text>, _>(prepared.as_ref().map(|item| item.source_svg.as_str()))
    .bind::<Nullable<diesel::sql_types::Jsonb>, _>(prepared.as_ref().map(|item| &item.design_json))
    .bind::<Nullable<diesel::sql_types::Jsonb>, _>(prepared_scope.as_ref())
    .bind::<Nullable<Text>, _>(prepared.as_ref().and_then(|item| item.image_cid.as_deref()))
    .bind::<Nullable<Text>, _>(prepared.as_ref().and_then(|item| item.image_alt.as_deref()))
    .bind::<Nullable<diesel::sql_types::Binary>, _>(
        prepared
            .as_ref()
            .and_then(|item| item.image_jpeg.as_deref()),
    )
    .bind::<Nullable<Bool>, _>(payload.is_default)
    .bind::<Nullable<Bool>, _>(payload.is_active)
    .execute(&mut conn);
    match result {
        Ok(rows) if rows > 0 => Json(json!({
            "success": true,
            "id": id,
            "image_cid": prepared.as_ref().and_then(|item| item.image_cid.clone()),
            "has_image": prepared.as_ref().map(|item| item.image_jpeg.is_some()).unwrap_or(false),
        }))
        .into_response(),
        Ok(_) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "success": false, "error": "Signature not found" })),
        )
            .into_response(),
        Err(error) => {
            log::warn!("Failed to update signature: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "success": false,
                    "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                        &error, "botemail::handlers::signatures", None)
                })),
            )
                .into_response()
        }
    }
}

/// Validates the vector source and flattens the uploaded JPEG without storing
/// anything. The editor calls this before saving, so an invalid design never
/// reaches the database and no public asset is created.
pub async fn render_signature(
    headers: axum::http::HeaderMap,
    Json(payload): Json<RenderSignatureRequest>,
) -> impl IntoResponse {
    if extract_user_from_session(&headers).is_err() {
        return (
            StatusCode::UNAUTHORIZED,
            Json(json!({ "success": false, "error": "Authentication required" })),
        )
            .into_response();
    }
    let source = payload.source_svg.as_deref().unwrap_or_default();
    let sanitised_source = if source.trim().is_empty() {
        None
    } else {
        match sanitize_svg(source) {
            Ok(vector) => Some(vector),
            Err(error) => return design_error(&error).into_response(),
        }
    };
    let mut design = match sanitize_design(payload.design.as_ref().unwrap_or(&Value::Null)) {
        Ok(design) => design,
        Err(error) => return design_error(&error).into_response(),
    };
    let image = match prepare_jpeg(
        &payload.image_jpeg_base64,
        payload.image_background.as_deref().unwrap_or("#ffffff"),
        payload.image_alt.as_deref().unwrap_or(""),
        None,
    ) {
        Ok(image) => image,
        Err(error) => return design_error(&error).into_response(),
    };
    if let Some(object) = design.as_object_mut() {
        object.insert("logo_alt".to_string(), Value::String(image.alt.clone()));
    }
    let html = crate::signature_design::design_html(&design, Some(&image.content_id));
    let source_text = sanitised_source
        .as_ref()
        .map(|vector| vector.text.as_str())
        .unwrap_or_default();
    let plain = crate::signature_design::design_text(&design, source_text);
    let fallback_plain = if plain.is_empty() {
        strip_html_tags(&html)
    } else {
        plain
    };
    Json(json!({
        "success": true,
        "mime": "image/jpeg",
        "content_id": image.content_id,
        "alt": image.alt,
        "width": image.width,
        "height": image.height,
        "jpeg_base64": STANDARD.encode(&image.jpeg),
        "source_svg": sanitised_source.map(|vector| vector.markup).unwrap_or_default(),
        "content_html": html,
        "content_plain": fallback_plain,
    }))
    .into_response()
}

pub async fn delete_signature(
    State(state): State<Arc<AppState>>,
    headers: axum::http::HeaderMap,
    Path(id): Path<String>,
) -> impl IntoResponse {
    let user_id = match extract_user_from_session(&headers) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "success": false, "error": "Authentication required" })),
            )
                .into_response()
        }
    };
    let signature_id = match Uuid::parse_str(&id) {
        Ok(id) => id,
        Err(_) => {
            return (
                StatusCode::BAD_REQUEST,
                Json(json!({ "success": false, "error": "Invalid signature ID" })),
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
                    "success": false,
                    "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                        &error, "botemail::handlers::signatures", None)
                })),
            )
                .into_response()
        }
    };
    let result = diesel::sql_query(
        "UPDATE email_signatures SET is_active = false, updated_at = NOW() \
         WHERE id = $1 AND user_id = $2",
    )
    .bind::<DieselUuid, _>(signature_id)
    .bind::<DieselUuid, _>(user_id)
    .execute(&mut conn);
    match result {
        Ok(rows) if rows > 0 => Json(json!({ "success": true, "id": id })).into_response(),
        Ok(_) => (
            StatusCode::NOT_FOUND,
            Json(json!({ "success": false, "error": "Signature not found" })),
        )
            .into_response(),
        Err(error) => {
            log::warn!("Failed to delete signature: {error}");
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(json!({
                    "success": false,
                    "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(
                        &error, "botemail::handlers::signatures", None)
                })),
            )
                .into_response()
        }
    }
}
