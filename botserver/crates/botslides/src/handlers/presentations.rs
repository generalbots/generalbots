use crate::auth::SlidesUser;
use crate::storage::{
    create_new_presentation, create_presentation_with, delete_presentation_from_drive,
    list_presentations_from_drive, load_presentation_by_id, load_presentation_from_drive,
    save_presentation_to_drive, DriveOps, PRESENTATION_NOT_FOUND,
};
use crate::types::{
    CreatePresentationRequest, LoadQuery, Presentation, PresentationMetadata, SaveResponse,
    SearchQuery,
};
use crate::SlidesState;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;

mod diagram_save;
mod save;
mod save_target;
mod scene_read;
pub mod theme_accent;
pub use save::{handle_rename_presentation, handle_save_presentation};
pub use scene_read::{PresentationReadResponse, SceneGeometryIssue};

/// A deck read that failed for a reason other than "not found" is transient.
///
/// #3734 — answering `404` made the client treat a temporary Drive/parse
/// failure as a missing deck and render a blank replacement; returning `503`
/// with `retryable: true` lets the editor keep the deck it already has and
/// offer a retry instead. The raw error stays in the server log.
pub(crate) fn deck_read_failure(error: String) -> (StatusCode, Json<serde_json::Value>) {
    if error == PRESENTATION_NOT_FOUND {
        return (
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": error })),
        );
    }
    log::warn!("slides: deck read failed, refusing to treat it as missing: {error}");
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(serde_json::json!({
            "error": "Could not read the presentation. Your current deck was not changed — try again.",
            "code": "deck_read_failed",
            "retryable": true
        })),
    )
}

pub async fn handle_new_presentation<D: DriveOps>(
    State(_state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
) -> Result<Json<Presentation>, (StatusCode, Json<serde_json::Value>)> {
    Ok(Json(create_new_presentation(user.owner_id())))
}

/// `POST /api/slides/new` — create a deck from `{title, slides}` and return it
/// with the id the deep link opens (#2143).
pub async fn handle_create_presentation<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<CreatePresentationRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let deck =
        create_presentation_with(user.owner_id(), req.title.as_deref(), req.slides.as_deref());

    if let Some(drive) = &state.drive {
        if let Err(e) = save_presentation_to_drive(drive, user.owner_id(), &deck).await {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(
                    serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botslides::handlers::presentations", None)}),
                ),
            ));
        }
    }
    crate::access::ensure_deck_owner(&state, &deck.id, &user);
    let mut requested = req.measurement.as_ref().or(req.analytics.as_ref());
    for (key, value) in &req.extra {
        let lower = key.to_ascii_lowercase();
        if lower.contains("measure") || lower.contains("consent")
            || lower.contains("privacy") || lower.contains("analytics")
        {
            requested = Some(value);
            break;
        }
    }
    let measurement = if requested.is_some()
        || req.measurement_enabled.is_some()
        || req.workspace_enabled.is_some()
        || req.retention_days.is_some()
    {
        let (mut enabled, mut workspace_enabled, mut retention_days) = requested
            .map(crate::analytics::config::parse_measurement_value)
            .unwrap_or((None, None, None));
        if req.measurement_enabled.is_some() {
            enabled = req.measurement_enabled;
        }
        if req.workspace_enabled.is_some() {
            workspace_enabled = req.workspace_enabled;
        }
        if req.retention_days.is_some() {
            retention_days = req.retention_days;
        }
        match state.conn.get() {
            Ok(mut conn) => crate::analytics::config::set_measurement(
                &mut conn,
                &deck.id,
                user.owner_id(),
                enabled.unwrap_or(true),
                workspace_enabled,
                retention_days,
            )
            .unwrap_or_else(|error| {
                log::warn!("slides measurement create save failed: {error}");
                crate::analytics::config::MeasurementConfig::disabled(
                    crate::analytics::config::DEFAULT_RETENTION_DAYS,
                )
            }),
            Err(error) => {
                log::debug!("slides measurement create pool unavailable: {error}");
                crate::analytics::config::MeasurementConfig::disabled(
                    crate::analytics::config::DEFAULT_RETENTION_DAYS,
                )
            }
        }
    } else {
        crate::analytics::config::MeasurementConfig::disabled(
            crate::analytics::config::DEFAULT_RETENTION_DAYS,
        )
    };
    let mut body = serde_json::to_value(&deck).map_err(|error| {
        log::warn!("slides create serialization failed: {error}");
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            Json(serde_json::json!({ "error": "Presentation unavailable" })),
        )
    })?;
    if let Some(object) = body.as_object_mut() {
        object.insert(
            "measurement".to_string(),
            serde_json::to_value(measurement).unwrap_or(serde_json::Value::Null),
        );
    }
    Ok(Json(body))
}

/// Decks visible to `user`: their own namespace plus every deck explicitly
/// shared with them, read from the owner's namespace (#3059).
///
/// Grants are resolved in `access.rs`; a deck with no grant is never added.
/// Listing the owner's prefix still applies the storage-level owner check, so
/// a forged object in the wrong prefix cannot leak into a collaborator's
/// library.
pub(crate) async fn list_visible_presentations<D: DriveOps>(
    state: &SlidesState<D>,
    user: &SlidesUser,
) -> Vec<PresentationMetadata> {
    let Some(drive) = state.drive.as_ref() else {
        return Vec::new();
    };

    let mut presentations = match list_presentations_from_drive(drive, user.owner_id()).await {
        Ok(items) => items,
        Err(e) => {
            log::error!("Failed to list presentations: {e}");
            Vec::new()
        }
    };
    let mut seen: HashSet<String> = presentations.iter().map(|item| item.id.clone()).collect();

    let mut shared_by_owner: HashMap<String, Vec<String>> = HashMap::new();
    for (owner, deck_id) in crate::access::shared_deck_namespaces(state, user).await {
        if seen.contains(&deck_id) {
            continue;
        }
        shared_by_owner.entry(owner).or_default().push(deck_id);
    }

    for (owner, deck_ids) in shared_by_owner {
        let wanted: HashSet<String> = deck_ids.into_iter().collect();
        match list_presentations_from_drive(drive, &owner).await {
            Ok(shared) => {
                for deck in shared {
                    if wanted.contains(&deck.id) && seen.insert(deck.id.clone()) {
                        presentations.push(deck);
                    }
                }
            }
            Err(e) => log::warn!("Failed to list shared presentations in {owner}: {e}"),
        }
    }

    presentations.sort_by_key(|item| Reverse(item.updated_at));
    presentations
}

pub async fn handle_list_presentations<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
) -> Result<Json<Vec<PresentationMetadata>>, (StatusCode, Json<serde_json::Value>)> {
    Ok(Json(list_visible_presentations(&state, &user).await))
}

pub async fn handle_search_presentations<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Query(query): Query<SearchQuery>,
) -> Result<Json<Vec<PresentationMetadata>>, (StatusCode, Json<serde_json::Value>)> {
    let presentations = list_visible_presentations(&state, &user).await;

    let filtered = if let Some(q) = query.q {
        let q_lower = q.to_lowercase();
        presentations
            .into_iter()
            .filter(|p| p.name.to_lowercase().contains(&q_lower))
            .collect()
    } else {
        presentations
    };

    Ok(Json(filtered))
}

pub async fn handle_load_presentation<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Query(query): Query<LoadQuery>,
) -> Result<Json<PresentationReadResponse>, (StatusCode, Json<serde_json::Value>)> {
    // A collaborator opens the owner's copy; a caller with no grant is
    // refused instead of silently getting an empty deck (#3059).
    let include_scene_geometry = scene_read::includes_scene_geometry(&query);
    let deck_id = match query.id.as_deref() {
        Some(id) if !id.trim().is_empty() => id.to_string(),
        _ => {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "id is required" })),
            ))
        }
    };
    let scope = crate::access::resolve_deck_scope_with_own(&state, &deck_id, &user).await;
    if !scope.can_read() {
        return Err(crate::handlers::slides_acl_denied());
    }

    let drive = state.drive.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "Drive not configured" })),
        )
    })?;

    match load_presentation_from_drive(drive, &scope.storage_owner, &Some(deck_id)).await {
        Ok(presentation) => {
            let presentation = if scope.can_write() {
                presentation
            } else {
                crate::handlers::shared_link::audience_deck(presentation)
            };
            Ok(Json(
                scene_read::presentation_read_response(
                    drive,
                    &scope.storage_owner,
                    presentation,
                    include_scene_geometry,
                )
                .await,
            ))
        }
        Err(e) => Err(deck_read_failure(e)),
    }
}

pub async fn handle_delete_presentation<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<LoadQuery>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let id = req
        .id
        .as_deref()
        .map(str::trim)
        .filter(|id| !id.is_empty())
        .ok_or_else(|| {
            (
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "id is required" })),
            )
        })?;

    // Deleting is an owner action; an editor grant covers edits, not removal.
    let scope = crate::access::resolve_deck_scope_with_own(&state, id, &user).await;
    if !scope.role.trim().eq_ignore_ascii_case("owner") {
        return Err(crate::handlers::slides_acl_denied());
    }

    if let Some(drive) = &state.drive {
        if let Err(e) = delete_presentation_from_drive(drive, &scope.storage_owner, id).await {
            // A missing id (including another user's deck) is a 404, not a
            // silent success (#2137).
            let status = if e == "Presentation not found" {
                StatusCode::NOT_FOUND
            } else {
                StatusCode::INTERNAL_SERVER_ERROR
            };
            return Err((
                status,
                Json(
                    serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botslides::handlers::presentations", None)}),
                ),
            ));
        }
    }

    crate::analytics::store::delete_deck_analytics_for_state(&state, id);
    Ok(Json(SaveResponse {
        id: id.to_string(),
        success: true,
        message: Some("Presentation deleted".to_string()),
    }))
}

pub async fn handle_get_presentation_by_id<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Query(query): Query<LoadQuery>,
    Path(presentation_id): Path<String>,
) -> Result<Json<PresentationReadResponse>, (StatusCode, Json<serde_json::Value>)> {
    let include_scene_geometry = scene_read::includes_scene_geometry(&query);
    let scope = crate::access::resolve_deck_scope_with_own(&state, &presentation_id, &user).await;
    if !scope.can_read() {
        return Err(crate::handlers::slides_acl_denied());
    }

    let drive = state.drive.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "Drive not configured" })),
        )
    })?;

    match load_presentation_by_id(drive, &scope.storage_owner, &presentation_id).await {
        Ok(presentation) => {
            let presentation = if scope.can_write() {
                presentation
            } else {
                crate::handlers::shared_link::audience_deck(presentation)
            };
            let mut response = scene_read::presentation_read_response(
                drive,
                &scope.storage_owner,
                presentation,
                include_scene_geometry,
            )
            .await;
            response.measurement = Some(
                crate::analytics::config::measurement_config_for_state(
                    &state,
                    &presentation_id,
                    &scope.storage_owner,
                ),
            );
            Ok(Json(response))
        }
        Err(e) => Err(deck_read_failure(e)),
    }
}

#[cfg(test)]
#[path = "presentations/scene_read_tests.rs"]
mod scene_read_tests;

#[cfg(test)]
#[path = "presentations/save_read_tests.rs"]
mod save_read_tests;

#[cfg(test)]
#[path = "presentations/diagram_save_tests.rs"]
mod diagram_save_tests;
