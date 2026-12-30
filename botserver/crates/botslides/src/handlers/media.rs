use crate::auth::SlidesUser;
use crate::handlers::slides::guard_source_version;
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

#[cfg(test)]
#[path = "media_caption_tests.rs"]
mod media_caption_tests;

#[cfg(test)]
mod media_url_tests {
    #[test]
    fn media_url_validation_refuses_invalid_and_accepts_safe_sources() {
        assert!(!super::valid_media_url("not-a-url", "image"));
        assert!(!super::valid_media_url("javascript:alert(1)", "video"));
        assert!(!super::valid_media_url("https://", "image"));
        assert!(!super::valid_media_url("//evil.example/x.png", "image"));
        assert!(super::valid_media_url("https://example.com/a.png", "image"));
        assert!(super::valid_media_url("http://localhost:3000/a.mp4", "video"));
        assert!(super::valid_media_url("/api/files/123", "video"));
        assert!(super::valid_media_url(
            "data:image/png;base64,AAAA",
            "image"
        ));
        assert!(!super::valid_media_url("data:image/png;base64,AAAA", "video"));
    }
}

#[path = "media_picture.rs"]
mod media_picture;

/// Media sources are persisted and rendered by the browser; validate absolute
/// HTTP(S) links, root-relative paths and inline media data URIs. Invalid
/// values (for example `not-a-url`) are refused before storing a broken item.
pub(crate) fn valid_media_url(src: &str, kind: &str) -> bool {
    let value = src.trim();
    if value.is_empty()
        || value.len() > 4096
        || value.chars().any(|ch| ch.is_control() || ch.is_whitespace())
    {
        return false;
    }
    if value.starts_with('/') {
        return !value.starts_with("//");
    }
    let lower = value.to_ascii_lowercase();
    if let Some(rest) = lower
        .strip_prefix("https://")
        .or_else(|| lower.strip_prefix("http://"))
    {
        let authority = rest.split(['/', '?', '#']).next().unwrap_or("");
        if authority.is_empty() || authority.len() > 255 {
            return false;
        }
        let host = authority
            .rsplit_once(':')
            .map(|(host, port)| {
                if port.is_empty() || !port.chars().all(|ch| ch.is_ascii_digit()) {
                    authority
                } else {
                    host
                }
            })
            .unwrap_or(authority);
        if host.starts_with('.') || host.contains("..") {
            return false;
        }
        return host.split('.').all(|label| {
            !label.is_empty()
                && label
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '-')
        });
    }
    let type_ok = match kind {
        "image" => value.starts_with("data:image/"),
        "video" | "audio" => {
            value.starts_with("data:video/") || value.starts_with("data:audio/")
        }
        _ => false,
    };
    type_ok && value.contains(";base64,")
}

pub async fn handle_add_media<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(payload): Json<serde_json::Value>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let req: AddMediaRequest = serde_json::from_value(payload.clone()).map_err(|_| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({"error":"invalid_media_request"})),
        )
    })?;
    let kind = req
        .media
        .as_ref()
        .map(|m| m.media_type.clone())
        .or_else(|| req.media_type.clone())
        .unwrap_or_else(|| "image".to_string());
    if kind == "image" {
        let has_drive_source = payload.get("drive_source").is_some();
        let candidate = req
            .media
            .as_ref()
            .map(|media| media.src.as_str())
            .or(req.src.as_deref())
            .or(req.url.as_deref())
            .unwrap_or("");
        let image_url_ok = has_drive_source || valid_media_url(candidate, "image");
        if !image_url_ok {
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(serde_json::json!({
                    "error": "invalid_media_url",
                    "code": "invalid_media_url",
                })),
            ));
        }
        return media_picture::insert(state, user, req, payload).await;
    }
    let scope =
        crate::access::resolve_deck_scope_with_own(&state, &req.presentation_id, &user).await;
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
    guard_source_version(&state, &user_id, &presentation).await?;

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
                captions: None,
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
    if !valid_media_url(&media.src, &media.media_type) {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({
                "error": "invalid_media_url",
                "code": "invalid_media_url",
            })),
        ));
    }
    if let Some(track) = &media.captions {
        let start = media.start_time.unwrap_or(0.0);
        if !matches!(media.media_type.as_str(), "video" | "audio")
            || !start.is_finite()
            || start < 0.0
            || media.end_time.is_some_and(|e| !e.is_finite() || e <= start)
        {
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(serde_json::json!({"error":"invalid_media_bounds"})),
            ));
        }
        botslides_core::captions::build_caption_timeline(
            &track.webvtt,
            &track.language,
            (start * 1000.0).round() as u64,
            media.end_time.map(|e| (e * 1000.0).round() as u64),
        )
        .map_err(|error| {
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(serde_json::json!({"error":error})),
            )
        })?;
    }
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
    let scope =
        crate::access::resolve_deck_scope_with_own(&state, &req.presentation_id, &user).await;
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

    let deck_path = format!(
        "{}/{}.json",
        crate::storage::get_user_presentations_path(&user_id),
        req.presentation_id
    );
    let write_version = if req.captions.is_some() {
        Some(
            drive
                .get_object_versioned("gbo", &deck_path)
                .await
                .map_err(|_| {
                    (
                        StatusCode::CONFLICT,
                        Json(serde_json::json!({"error":"revision_unavailable"})),
                    )
                })?
                .version,
        )
    } else {
        None
    };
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

    guard_source_version(&state, &user_id, &presentation).await?;

    if req.slide_index >= presentation.slides.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid slide index" })),
        ));
    }

    let slide = &presentation.slides[req.slide_index];
    if req.slide_id.as_ref().is_some_and(|id| id != &slide.id)
        || (req.captions.is_some()
            && (req.slide_id.is_none()
                || req.expected_updated_at.as_deref()
                    != Some(&presentation.updated_at.to_rfc3339())))
    {
        return Err((
            StatusCode::CONFLICT,
            Json(serde_json::json!({"error":"stale_revision"})),
        ));
    }
    let existing = slide
        .media
        .as_ref()
        .and_then(|items| items.iter().find(|m| m.id == req.media_id))
        .ok_or_else(|| {
            (
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({"error":"media_not_found"})),
            )
        })?;
    let start = req.start_time.or(existing.start_time).unwrap_or(0.0);
    let end = req.end_time.or(existing.end_time);
    if !start.is_finite() || start < 0.0 || end.is_some_and(|e| !e.is_finite() || e <= start) {
        return Err((
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({"error":"invalid_trim"})),
        ));
    }
    if let Some(track) = req.captions.as_ref().or(existing.captions.as_ref()) {
        if !matches!(existing.media_type.as_str(), "video" | "audio") {
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(serde_json::json!({"error":"invalid_media_type"})),
            ));
        }
        botslides_core::captions::build_caption_timeline(
            &track.webvtt,
            &track.language,
            (start * 1000.0).round() as u64,
            end.map(|e| (e * 1000.0).round() as u64),
        )
        .map_err(|error| {
            (
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(serde_json::json!({"error":error})),
            )
        })?;
    }
    if let Some(media_list) = &mut presentation.slides[req.slide_index].media {
        for media in media_list.iter_mut() {
            if media.id == req.media_id {
                if let Some(track) = &req.captions {
                    media.captions = Some(track.clone());
                }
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
    let saved = if let Some(version) = write_version {
        let bytes = serde_json::to_vec_pretty(&presentation).map_err(|_| {
            (
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(serde_json::json!({"error":"encoding_failed"})),
            )
        })?;
        drive
            .put_object_if_match("gbo", &deck_path, bytes, "application/json", Some(&version))
            .await
            .map(|_| ())
            .map_err(|_| "caption_write_conflict".to_string())
    } else {
        crate::storage::save_presentation_to_drive(drive, &user_id, &presentation).await
    };
    if let Err(e) = saved {
        if req.captions.is_some() {
            return Err((
                StatusCode::CONFLICT,
                Json(serde_json::json!({"error":"caption_write_conflict"})),
            ));
        }
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(
                serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botslides::handlers::media", None)}),
            ),
        ));
    }

    Ok(Json(
        serde_json::json!({ "success": true, "updated_at": presentation.updated_at.to_rfc3339() }),
    ))
}

pub async fn handle_delete_media<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<DeleteMediaRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let scope =
        crate::access::resolve_deck_scope_with_own(&state, &req.presentation_id, &user).await;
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

    guard_source_version(&state, &user_id, &presentation).await?;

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
    Ok(Json(ListMediaResponse {
        media,
        updated_at: presentation.updated_at.to_rfc3339(),
        slide_id: presentation.slides[slide_index].id.clone(),
    }))
}
