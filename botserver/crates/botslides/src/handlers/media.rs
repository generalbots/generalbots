use crate::auth::SlidesUser;
use crate::storage::{load_presentation_by_id, DriveOps};
use crate::types::{
    AddMediaRequest, DeleteMediaRequest, ListMediaResponse, MediaElement, UpdateMediaRequest,
};
use crate::SlidesState;
use axum::{
    extract::{Query, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use std::collections::HashMap;
use std::sync::Arc;

pub async fn handle_add_media<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<AddMediaRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let scope = crate::access::resolve_deck_scope_with_own(&state, &req.presentation_id, &user).await;
    if !scope.can_write() {
        return Err(crate::handlers::slides_acl_denied());
    }
    let user_id = scope.storage_owner;

    let drive = state.drive.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "Drive not configured" })),
        )
    })?;

    let mut presentation = load_presentation_by_id(drive, &user_id, &req.presentation_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(botsecurity_core::error_sanitizer::log_and_sanitize_json(
                    &e,
                    "botslides::handlers::media",
                    None,
                )),
            )
        })?;

    if req.slide_index >= presentation.slides.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid slide index" })),
        ));
    }

    let media = match req.media.clone() {
        Some(media) => media,
        None => {
            // Both fields are optional by design; the explicit check below
            // rejects an absent URL, so no warning is needed here.
            let src = match req.url.clone().or_else(|| req.src.clone()) {
                Some(src) => src,
                None => String::new(),
            };
            if src.trim().is_empty() {
                return Err((
                    StatusCode::UNPROCESSABLE_ENTITY,
                    Json(serde_json::json!({ "error": "image url required" })),
                ));
            }
            MediaElement {
                id: uuid::Uuid::new_v4().to_string(),
                media_type: req
                    .media_type
                    .clone()
                    .unwrap_or_else(|| "image".to_string()),
                src,
                poster: None,
                autoplay: false,
                loop_playback: false,
                muted: false,
                controls: false,
                start_time: None,
                end_time: None,
                volume: None,
                x: 80.0,
                y: 80.0,
                width: 480.0,
                height: 320.0,
            }
        }
    };
    let media_list = presentation.slides[req.slide_index]
        .media
        .get_or_insert_with(Vec::new);
    media_list.push(media.clone());
    presentation.updated_at = Utc::now();

    if let Err(e) = crate::storage::save_presentation_to_drive(drive, &user_id, &presentation).await
    {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(
                serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botslides::handlers::media", None)}),
            ),
        ));
    }

    Ok(Json(serde_json::json!({ "success": true, "media": media })))
}

pub async fn handle_update_media<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<UpdateMediaRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let scope = crate::access::resolve_deck_scope_with_own(&state, &req.presentation_id, &user).await;
    if !scope.can_write() {
        return Err(crate::handlers::slides_acl_denied());
    }
    let user_id = scope.storage_owner;

    let drive = state.drive.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "Drive not configured" })),
        )
    })?;

    let mut presentation = load_presentation_by_id(drive, &user_id, &req.presentation_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(botsecurity_core::error_sanitizer::log_and_sanitize_json(
                    &e,
                    "botslides::handlers::media",
                    None,
                )),
            )
        })?;

    if req.slide_index >= presentation.slides.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid slide index" })),
        ));
    }

    if let Some(media_list) = &mut presentation.slides[req.slide_index].media {
        for media in media_list.iter_mut() {
            if media.id == req.media_id {
                if let Some(autoplay) = req.autoplay {
                    media.autoplay = autoplay;
                }
                if let Some(loop_playback) = req.loop_playback {
                    media.loop_playback = loop_playback;
                }
                if let Some(muted) = req.muted {
                    media.muted = muted;
                }
                if let Some(volume) = req.volume {
                    media.volume = Some(volume);
                }
                if let Some(start_time) = req.start_time {
                    media.start_time = Some(start_time);
                }
                if let Some(end_time) = req.end_time {
                    media.end_time = Some(end_time);
                }
                break;
            }
        }
    }

    presentation.updated_at = Utc::now();
    if let Err(e) = crate::storage::save_presentation_to_drive(drive, &user_id, &presentation).await
    {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(
                serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botslides::handlers::media", None)}),
            ),
        ));
    }

    Ok(Json(serde_json::json!({ "success": true })))
}

pub async fn handle_delete_media<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<DeleteMediaRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let scope = crate::access::resolve_deck_scope_with_own(&state, &req.presentation_id, &user).await;
    if !scope.can_write() {
        return Err(crate::handlers::slides_acl_denied());
    }
    let user_id = scope.storage_owner;

    let drive = state.drive.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "Drive not configured" })),
        )
    })?;

    let mut presentation = load_presentation_by_id(drive, &user_id, &req.presentation_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(botsecurity_core::error_sanitizer::log_and_sanitize_json(
                    &e,
                    "botslides::handlers::media",
                    None,
                )),
            )
        })?;

    if req.slide_index >= presentation.slides.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid slide index" })),
        ));
    }

    if let Some(media_list) = &mut presentation.slides[req.slide_index].media {
        media_list.retain(|m| m.id != req.media_id);
    }

    presentation.updated_at = Utc::now();
    if let Err(e) = crate::storage::save_presentation_to_drive(drive, &user_id, &presentation).await
    {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(
                serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botslides::handlers::media", None)}),
            ),
        ));
    }

    Ok(Json(serde_json::json!({ "success": true })))
}

pub async fn handle_list_media<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<ListMediaResponse>, (StatusCode, Json<serde_json::Value>)> {
    let presentation_id = match params.get("presentation_id") {
        Some(id) => id.clone(),
        None => {
            log::warn!("slides list-media: missing presentation_id query parameter");
            String::new()
        }
    };
    let slide_index: usize = params
        .get("slide_index")
        .and_then(|s| s.parse().ok())
        .unwrap_or(0);
    let scope = crate::access::resolve_deck_scope_with_own(&state, &presentation_id, &user).await;
    if !scope.can_read() {
        return Err(crate::handlers::slides_acl_denied());
    }
    let user_id = scope.storage_owner;

    let drive = state.drive.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "Drive not configured" })),
        )
    })?;

    let presentation = load_presentation_by_id(drive, &user_id, &presentation_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(botsecurity_core::error_sanitizer::log_and_sanitize_json(
                    &e,
                    "botslides::handlers::media",
                    None,
                )),
            )
        })?;

    if slide_index >= presentation.slides.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid slide index" })),
        ));
    }

    // A slide without media is normal; return an empty list, not a warning.
    let media = match presentation.slides[slide_index].media.clone() {
        Some(media) => media,
        None => Vec::new(),
    };
    Ok(Json(ListMediaResponse { media }))
}
