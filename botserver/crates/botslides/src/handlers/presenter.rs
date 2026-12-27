use crate::auth::SlidesUser;
use crate::storage::{load_presentation_by_id, DriveOps};
use crate::types::{
    EndPresenterRequest, PresenterNotesResponse, PresenterSession, PresenterSessionResponse,
    StartPresenterRequest, UpdatePresenterRequest,
};
use crate::SlidesState;
use axum::{
    extract::{Query, State},
    http::StatusCode,
    Json,
};
use std::collections::HashMap;
use std::sync::{Arc, LazyLock, RwLock};

static PRESENTER_SESSIONS: LazyLock<RwLock<HashMap<String, PresenterSession>>> =
    LazyLock::new(|| RwLock::new(HashMap::new()));

pub async fn handle_start_presenter<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<StartPresenterRequest>,
) -> Result<Json<PresenterSessionResponse>, (StatusCode, Json<serde_json::Value>)> {
    let presentation_id = req.presentation_id.trim();
    if presentation_id.is_empty() || presentation_id == "current" || presentation_id == "new" {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({
                "error": "Save the presentation before presenting it.",
                "code": "slides_present_unsaved",
                "retryable": false
            })),
        ));
    }

    let drive = state.drive.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "Drive not configured" })),
        )
    })?;

    let scope = crate::access::resolve_deck_scope_with_own(&state, presentation_id, &user).await;
    if !scope.can_read() {
        return Err(crate::handlers::slides_acl_denied());
    }
    let user_id = scope.storage_owner;
    let _presentation = load_presentation_by_id(drive, &user_id, presentation_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(botsecurity_core::error_sanitizer::log_and_sanitize_json(
                    &e,
                    "botslides::handlers::presenter",
                    None,
                )),
            )
        })?;

    let session = PresenterSession {
        id: uuid::Uuid::new_v4().to_string(),
        presentation_id: presentation_id.to_string(),
        current_slide: 0,
        started_at: chrono::Utc::now(),
        elapsed_time: Some(0),
        is_paused: false,
        settings: req.settings,
    };

    if let Ok(mut sessions) = PRESENTER_SESSIONS.write() {
        sessions.insert(session.id.clone(), session.clone());
    }

    Ok(Json(PresenterSessionResponse { session }))
}

pub async fn handle_update_presenter<D: DriveOps>(
    State(_state): State<Arc<SlidesState<D>>>,
    Json(req): Json<UpdatePresenterRequest>,
) -> Result<Json<PresenterSessionResponse>, (StatusCode, Json<serde_json::Value>)> {
    let session_id = if req.session_id.is_empty() {
        req.presentation_id.as_deref().and_then(|presentation_id| {
            PRESENTER_SESSIONS.read().ok().and_then(|sessions| {
                sessions
                    .values()
                    .filter(|session| session.presentation_id == presentation_id)
                    .max_by_key(|session| session.started_at.timestamp_millis())
                    .map(|session| session.id.clone())
            })
        })
    } else {
        Some(req.session_id.clone())
    };
    let Some(session_id) = session_id else {
        return Err((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": "Session not found" })),
        ));
    };
    let session = if let Ok(mut sessions) = PRESENTER_SESSIONS.write() {
        if let Some(session) = sessions.get_mut(&session_id) {
            if let Some(current_slide) = req.current_slide {
                session.current_slide = current_slide;
            }
            if let Some(is_paused) = req.is_paused {
                session.is_paused = is_paused;
            }
            if let Some(settings) = req.settings {
                session.settings = settings;
            }
            session.clone()
        } else {
            return Err((
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": "Session not found" })),
            ));
        }
    } else {
        return Err((
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "Failed to access sessions" })),
        ));
    };

    Ok(Json(PresenterSessionResponse { session }))
}

pub async fn handle_end_presenter<D: DriveOps>(
    State(_state): State<Arc<SlidesState<D>>>,
    Json(req): Json<EndPresenterRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let session_id = if req.session_id.is_empty() {
        req.presentation_id.as_deref().and_then(|presentation_id| {
            PRESENTER_SESSIONS.read().ok().and_then(|sessions| {
                sessions
                    .values()
                    .filter(|session| session.presentation_id == presentation_id)
                    .max_by_key(|session| session.started_at.timestamp_millis())
                    .map(|session| session.id.clone())
            })
        })
    } else {
        Some(req.session_id.clone())
    };
    if let (Some(session_id), Ok(mut sessions)) = (session_id, PRESENTER_SESSIONS.write()) {
        sessions.remove(&session_id);
    }

    Ok(Json(serde_json::json!({ "success": true })))
}

pub(crate) fn resolve_notes_index(
    slides: &[crate::types::Slide],
    stable_id: Option<&str>,
    requested_index: Option<usize>,
) -> Result<usize, (StatusCode, Json<serde_json::Value>)> {
    if let Some(raw_id) = stable_id.map(str::trim).filter(|value| !value.is_empty()) {
        if let Some(index) = slides.iter().position(|slide| slide.id == raw_id) {
            if let Some(requested) = requested_index.filter(|requested| *requested != index) {
                return Err((
                    StatusCode::CONFLICT,
                    Json(serde_json::json!({
                        "error": "Slide moved",
                        "code": "slide_moved",
                        "slide_id": raw_id,
                        "slide_index": index,
                        "requested_index": requested
                    })),
                ));
            }
            return Ok(index);
        }
        // Legacy/fallback keys carry the positional index explicitly. They are
        // accepted only when the id did not resolve, so a real slide id always
        // wins over a stale numeric fallback.
        let fallback = raw_id.strip_prefix("s:").unwrap_or(raw_id);
        if let Ok(index) = fallback.parse::<usize>() {
            if index < slides.len() {
                if let Some(requested) = requested_index.filter(|requested| *requested != index) {
                    return Err((
                        StatusCode::CONFLICT,
                        Json(serde_json::json!({
                            "error": "Slide moved",
                            "code": "slide_moved",
                            "slide_id": raw_id,
                            "slide_index": index,
                            "requested_index": requested
                        })),
                    ));
                }
                return Ok(index);
            }
        }
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid slide id" })),
        ));
    }
    let index = requested_index.unwrap_or(0);
    if index >= slides.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid slide index" })),
        ));
    }
    Ok(index)
}

pub async fn handle_get_presenter_notes<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<PresenterNotesResponse>, (StatusCode, Json<serde_json::Value>)> {
    let presentation_id = match params
        .get("presentation_id")
        .or_else(|| params.get("id"))
        .map(|id| id.trim())
        .filter(|id| !id.is_empty())
    {
        Some(id) => id.to_string(),
        None => {
            log::warn!("slides presenter notes: missing presentation_id query parameter");
            return Err((
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "Missing presentation_id" })),
            ));
        }
    };
    let requested_index: Option<usize> = match params.get("slide_index") {
        Some(value) if !value.trim().is_empty() => match value.trim().parse::<usize>() {
            Ok(index) => Some(index),
            Err(_) => {
                return Err((
                    StatusCode::BAD_REQUEST,
                    Json(serde_json::json!({ "error": "Invalid slide index" })),
                ));
            }
        },
        _ => None,
    };
    let stable_id = params
        .get("slide_id")
        .or_else(|| params.get("slide_key"))
        .map(String::as_str);
    let scope = crate::access::resolve_deck_scope_with_own(&state, &presentation_id, &user).await;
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

    let presentation = load_presentation_by_id(drive, &user_id, &presentation_id)
        .await
        .map_err(|e| {
            (
                StatusCode::NOT_FOUND,
                Json(botsecurity_core::error_sanitizer::log_and_sanitize_json(
                    &e,
                    "botslides::handlers::presenter",
                    None,
                )),
            )
        })?;

    let slide_index = resolve_notes_index(&presentation.slides, stable_id, requested_index)?;
    let notes = presentation.slides[slide_index].notes.clone();
    let next_slide_notes = presentation
        .slides
        .get(slide_index + 1)
        .and_then(|slide| slide.notes.clone());

    Ok(Json(PresenterNotesResponse {
        slide_index,
        notes,
        next_slide_notes,
        next_slide_thumbnail: None,
    }))
}

#[cfg(test)]
mod tests {
    use super::resolve_notes_index;
    use crate::utils::{create_blank_slide, create_default_theme};

    fn slides() -> Vec<crate::types::Slide> {
        let theme = create_default_theme();
        ["first", "middle", "last"]
            .iter()
            .map(|id| {
                let mut slide = create_blank_slide(&theme);
                slide.id = (*id).to_string();
                slide
            })
            .collect()
    }

    #[test]
    fn stable_slide_id_survives_reorder() {
        let mut list = slides();
        list.swap(0, 2);
        let index = resolve_notes_index(&list, Some("last"), None);
        assert!(
            matches!(index, Ok(0)),
            "the reordered slide id must resolve to its new index"
        );
    }

    #[test]
    fn stale_index_with_moved_stable_id_is_rejected() {
        let mut list = slides();
        list.swap(0, 2);
        let result = resolve_notes_index(&list, Some("last"), Some(2));
        assert!(
            result.is_err(),
            "a moved slide must not answer with another slide's notes"
        );
        let (status, body) = result.expect_err("conflict");
        assert_eq!(status, axum::http::StatusCode::CONFLICT);
        assert_eq!(body.0["code"], "slide_moved");
        assert_eq!(body.0["slide_index"], 0);
        assert_eq!(body.0["requested_index"], 2);
    }

    #[test]
    fn numeric_fallback_still_works_without_a_stable_id() {
        let list = slides();
        assert!(matches!(resolve_notes_index(&list, None, Some(1)), Ok(1)));
        assert!(matches!(
            resolve_notes_index(&list, Some("s:1"), None),
            Ok(1)
        ));
        assert!(resolve_notes_index(&list, None, Some(9)).is_err());
        assert!(resolve_notes_index(&list, Some("missing"), None).is_err());
    }
}
