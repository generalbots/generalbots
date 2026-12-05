use crate::auth::SlidesUser;
use crate::storage::{
    create_new_presentation, create_presentation_with, delete_presentation_from_drive,
    list_presentations_from_drive, load_presentation_by_id, load_presentation_from_drive,
    save_presentation_to_drive, DriveOps,
};
use crate::types::{
    CreatePresentationRequest, LoadQuery, Presentation, PresentationMetadata,
    SavePresentationRequest, SaveResponse, SearchQuery,
};
use crate::SlidesState;
use axum::{
    extract::{Path, Query, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use std::cmp::Reverse;
use std::collections::{HashMap, HashSet};
use std::sync::Arc;
use uuid::Uuid;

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
) -> Result<Json<Presentation>, (StatusCode, Json<serde_json::Value>)> {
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

    Ok(Json(deck))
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
    for (owner, deck_id) in crate::access::shared_deck_namespaces(state, user) {
        if seen.contains(&deck_id) {
            continue;
        }
        shared_by_owner
            .entry(owner)
            .or_default()
            .push(deck_id);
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
) -> Result<Json<Presentation>, (StatusCode, Json<serde_json::Value>)> {
    // A collaborator opens the owner's copy; a caller with no grant is
    // refused instead of silently getting an empty deck (#3059).
    let deck_id = match query.id.as_deref() {
        Some(id) if !id.trim().is_empty() => id.to_string(),
        _ => {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "id is required" })),
            ))
        }
    };
    let scope = crate::access::resolve_deck_scope(&state, &deck_id, &user);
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
        Ok(presentation) => Ok(Json(presentation)),
        Err(e) => Err((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": e })),
        )),
    }
}

/// `dir/sample.pptx` → `dir/sample.gbslides.pptx`; a path without an extension
/// gets `.gbslides.pptx` appended. Save-back never overwrites the source.
fn sibling_pptx_path(path: &str) -> String {
    let (dir, name) = match path.rsplit_once('/') {
        Some((dir, name)) => (format!("{dir}/"), name),
        None => (String::new(), path),
    };
    let stem = name.rsplit_once('.').map(|(stem, _)| stem).unwrap_or(name);
    format!("{dir}{stem}.gbslides.pptx")
}

/// `POST /api/slides/rename` — the title editor and the AI fill both post
/// `{presentation_id, title}` here. It is the save path with only the name
/// changed, so the same owner/editor gate and the same persistence apply.
#[derive(Debug, serde::Deserialize)]
pub struct RenamePresentationRequest {
    pub presentation_id: String,
    pub title: String,
}

pub async fn handle_rename_presentation<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<RenamePresentationRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    if req.presentation_id.trim().is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "presentation_id is required" })),
        ));
    }
    handle_save_presentation(
        State(state),
        user,
        Json(SavePresentationRequest {
            id: Some(req.presentation_id),
            name: Some(req.title),
            slides: None,
            theme: None,
        }),
    )
    .await
}

pub async fn handle_save_presentation<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<SavePresentationRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    if req.id.as_deref() == Some("current") {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(
                serde_json::json!({ "error": "Presentation id 'current' is not allowed; create a deck with a unique id first" }),
            ),
        ));
    }
    let presentation_id = req
        .id
        .filter(|id| !id.trim().is_empty())
        .unwrap_or_else(|| Uuid::new_v4().to_string());

    // Only the owner and an editor grant may write; a viewer/commenter save is
    // refused with a typed code instead of being persisted (#3059).
    let scope = crate::access::resolve_deck_scope(&state, &presentation_id, &user);
    if !scope.can_write() {
        return Err(crate::handlers::slides_acl_denied());
    }
    let storage_owner = scope.storage_owner;

    // Always start from the stored deck when it exists: that preserves the
    // import source identity (needed for save-back to the .pptx) and the
    // creation timestamp even when the client posts a full slides+theme
    // payload (#1710).
    let mut presentation = match state.drive.as_ref() {
        Some(drive) => load_presentation_by_id(drive, &storage_owner, &presentation_id)
            .await
            .ok(),
        None => None,
    }
    .unwrap_or_else(|| {
        let mut fresh = create_new_presentation(&storage_owner);
        fresh.id = presentation_id.clone();
        fresh
    });
    if let Some(name) = req.name {
        presentation.name = name;
    }
    if let Some(slides) = req.slides {
        presentation.slides = slides;
    }
    if let Some(theme) = req.theme {
        presentation.theme = theme;
    }
    presentation.updated_at = Utc::now();

    if let Some(drive) = &state.drive {
        if let Err(e) = save_presentation_to_drive(drive, &storage_owner, &presentation).await {
            return Err((
                StatusCode::INTERNAL_SERVER_ERROR,
                Json(
                    serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(&e, "botslides::handlers::presentations", None)}),
                ),
            ));
        }
        // Save-back: a deck imported from a Drive .pptx writes the exported
        // presentation next to the source as `{stem}.gbslides.pptx` — the same
        // parity the sheet app gives (a `.gbsheet.xlsx` sibling). The original
        // object is never overwritten: the exporter models text, shapes,
        // images and notes, not every source feature (tables), so replacing
        // the upload could silently drop content (#1710). A failure here never
        // discards the deck JSON saved above.
        //
        // The source bucket arrived in the import request, so it is not
        // trusted for a write: only the bot's own Drive bucket is accepted,
        // which blocks cross-tenant writes from a crafted import.
        // The slides state's get_default_bot returns the bot NAME together
        // with the id; the id can be the nil fallback. Resolve the drive
        // location by name so an org-hosted default bot maps to {org}.gborg
        // (resolving the nil id used to yield `.gbai` and skip every
        // save-back) (#1710).
        let bot_bucket = state.conn.get().ok().map(|mut conn| {
            let (_bot_id, bot_name) = (state.get_default_bot)(&mut conn);
            botbasic_core::utils::bot_drive_location_for_name(&mut conn, &bot_name).bucket
        });
        if let (Some(bucket), Some(path)) = (
            presentation.source_bucket.as_deref(),
            presentation.source_path.as_deref(),
        ) {
            if bot_bucket.as_deref() != Some(bucket) {
                log::warn!(
                    "slides save-back skipped: source bucket '{bucket}' is not the bot drive bucket"
                );
            } else {
                // #2041 — save-back keeps the original package when only text
                // changed; a structural edit regenerates and says so.
                match crate::pptx::export_presentation_pptx(drive, &storage_owner, &presentation)
                    .await
                {
                    Ok(exported) => {
                        // #2041 — the save response stays unchanged; the server
                        // log records whether the package was preserved or
                        // regenerated, and the export endpoint exposes the same
                        // value in a header.
                        log::info!(
                            "slides save-back {bucket}/{path}: {} package",
                            exported.fidelity
                        );
                        let sibling = sibling_pptx_path(path);
                        // GHSA-7g4m-qrx4-c49j — the save-back rewrites this
                        // key on every save, so its public links go first.
                        if let Err(e) = crate::storage::write_source_sibling(
                            drive,
                            &state.conn,
                            bucket,
                            &sibling,
                            exported.bytes,
                        )
                        .await
                        {
                            log::warn!("slides save-back skipped: {e}");
                        }
                    }
                    Err(e) => {
                        log::warn!("slides save-back export failed for {bucket}/{path}: {e}")
                    }
                }
            }
        }
    }

    // Make the deck shareable from a fresh save: the collab dialog grants
    // roles on top of an existing owner row.
    crate::access::ensure_deck_owner(&state, &presentation_id, &user);

    Ok(Json(SaveResponse {
        id: presentation_id,
        success: true,
        message: Some("Presentation saved successfully".to_string()),
    }))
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
    let scope = crate::access::resolve_deck_scope(&state, id, &user);
    if scope.role != "owner" {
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

    Ok(Json(SaveResponse {
        id: id.to_string(),
        success: true,
        message: Some("Presentation deleted".to_string()),
    }))
}

pub async fn handle_get_presentation_by_id<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Path(presentation_id): Path<String>,
) -> Result<Json<Presentation>, (StatusCode, Json<serde_json::Value>)> {
    let scope = crate::access::resolve_deck_scope(&state, &presentation_id, &user);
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
        Ok(presentation) => Ok(Json(presentation)),
        Err(e) => Err((
            StatusCode::NOT_FOUND,
            Json(serde_json::json!({ "error": e })),
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::sibling_pptx_path;

    #[test]
    fn save_back_uses_a_sibling_path() {
        assert_eq!(
            sibling_pptx_path("destacados/review.pptx"),
            "destacados/review.gbslides.pptx"
        );
        assert_eq!(sibling_pptx_path("review.pptx"), "review.gbslides.pptx");
        assert_eq!(
            sibling_pptx_path("folder/noext"),
            "folder/noext.gbslides.pptx"
        );
        assert_eq!(
            sibling_pptx_path("folder/two.dots.pptx"),
            "folder/two.dots.gbslides.pptx"
        );
    }
}
