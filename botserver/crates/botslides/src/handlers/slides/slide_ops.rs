//! Slide-level operations: add, delete, duplicate, reorder and notes.

use crate::auth::SlidesUser;
use crate::storage::{apply_slide_input, create_slide_with_layout, DriveOps};
use crate::types::{
    AddSlideRequest, AddSlideResponse, DeckSlideInput, DeleteSlideRequest, DuplicateSlideRequest,
    Presentation, ReorderSlidesRequest, SaveResponse, UpdateSlideNotesRequest,
};
use crate::SlidesState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};
use std::sync::{Arc, LazyLock};
use uuid::Uuid;

static SLIDE_INSERT_LOCKS: LazyLock<[tokio::sync::Mutex<()>; 64]> =
    LazyLock::new(|| std::array::from_fn(|_| tokio::sync::Mutex::new(())));

/// #3712 - a deck's revision is its `updated_at` epoch millisecond. Every
/// accepted write advances `updated_at`, so a caller can freeze the value and
/// have the service reject a later insert based on a stale snapshot.
fn revision_of(presentation: &Presentation) -> u64 {
    presentation.updated_at.timestamp_millis().max(0) as u64
}

/// Advances the deck revision and keeps it strictly increasing, so two inserts
/// that land in the same millisecond still hand the editor a new token.
fn advance_revision(presentation: &mut Presentation) -> u64 {
    let previous = presentation.updated_at;
    let now = Utc::now();
    presentation.updated_at = if now.timestamp_millis() > previous.timestamp_millis() {
        now
    } else {
        previous + chrono::Duration::milliseconds(1)
    };
    revision_of(presentation)
}

pub async fn handle_add_slide<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<AddSlideRequest>,
) -> Result<Json<AddSlideResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = write_scope!(&state, &req.presentation_id, &user);
    let generated_id = match req.operation_id.as_deref() {
        Some(key) if key.is_empty() || key.len() > 256 || key.chars().any(char::is_control) => {
            return Err((StatusCode::BAD_REQUEST, Json(serde_json::json!({
                "error": "Invalid slide operation identifier",
            }))));
        }
        Some(key) => {
            let identity = serde_json::json!([
                "gb.slides.generated-insert", user_id, req.presentation_id, key
            ]);
            Some(Uuid::new_v5(&Uuid::NAMESPACE_OID, identity.to_string().as_bytes()).to_string())
        }
        None => None,
    };

    let mut hasher = DefaultHasher::new();
    (user_id.as_str(), req.presentation_id.as_str()).hash(&mut hasher);
    let slot = hasher.finish() as usize % SLIDE_INSERT_LOCKS.len();
    let _insert = SLIDE_INSERT_LOCKS[slot].lock().await;
    let mut presentation = load_pres!(state, &user_id, &req.presentation_id);

    // #3712 - replay of an operation that already committed. The check runs
    // before the revision precondition: a retry carries the revision of the
    // request that wrote the slide, which the deck has since advanced, and
    // must still answer success instead of "stale".
    if generated_id
        .as_ref()
        .is_some_and(|id| presentation.slides.iter().any(|slide| &slide.id == id))
    {
        return Ok(Json(AddSlideResponse {
            id: req.presentation_id,
            success: true,
            message: Some("Slide already saved".to_string()),
            revision: Some(revision_of(&presentation)),
            replayed: true,
        }));
    }

    // #3712 - refuse to append to a deck that changed after the operation was
    // created. A mismatch means another writer owns this deck now; appending
    // would silently edit the wrong snapshot.
    if let Some(expected) = req.revision {
        let current = revision_of(&presentation);
        if expected != current {
            return Err((
                StatusCode::CONFLICT,
                Json(serde_json::json!({
                    "error": "stale revision: the deck changed after this operation was created",
                    "message": "The deck changed after this generation started. Reload the deck and retry the failed slides.",
                    "code": "stale_revision",
                    "revision": expected,
                    "current_revision": current,
                })),
            ));
        }
    }
    let mut new_slide = create_slide_with_layout(&req.layout, &presentation.theme);
    if let Some(id) = generated_id {
        new_slide.id = id;
    }
    let input = DeckSlideInput {
        title: req.title,
        body: req.body,
    };
    apply_slide_input(&mut new_slide, &input);

    if let Some(position) = req.position {
        if position <= presentation.slides.len() {
            presentation.slides.insert(position, new_slide);
        } else {
            presentation.slides.push(new_slide);
        }
    } else {
        presentation.slides.push(new_slide);
    }

    let revision = advance_revision(&mut presentation);
    save_pres!(state, &user_id, &presentation);

    Ok(Json(AddSlideResponse {
        id: req.presentation_id,
        success: true,
        message: Some("Slide added".to_string()),
        revision: Some(revision),
        replayed: false,
    }))
}

pub async fn handle_delete_slide<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<DeleteSlideRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = write_scope!(&state, &req.presentation_id, &user);
    let mut presentation = load_pres!(state, &user_id, &req.presentation_id);

    if req.slide_index >= presentation.slides.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid slide index" })),
        ));
    }

    presentation.slides.remove(req.slide_index);
    presentation.updated_at = Utc::now();
    save_pres!(state, &user_id, &presentation);

    Ok(Json(SaveResponse {
        id: req.presentation_id,
        success: true,
        message: Some("Slide deleted".to_string()),
    }))
}

pub async fn handle_duplicate_slide<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<DuplicateSlideRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = write_scope!(&state, &req.presentation_id, &user);
    let mut presentation = load_pres!(state, &user_id, &req.presentation_id);

    if req.slide_index >= presentation.slides.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid slide index" })),
        ));
    }

    let mut duplicated = presentation.slides[req.slide_index].clone();
    duplicated.id = Uuid::new_v4().to_string();
    presentation.slides.insert(req.slide_index + 1, duplicated);
    presentation.updated_at = Utc::now();
    save_pres!(state, &user_id, &presentation);

    Ok(Json(SaveResponse {
        id: req.presentation_id,
        success: true,
        message: Some("Slide duplicated".to_string()),
    }))
}

pub async fn handle_reorder_slides<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<ReorderSlidesRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = write_scope!(&state, &req.presentation_id, &user);
    let mut presentation = load_pres!(state, &user_id, &req.presentation_id);

    if req.slide_order.len() != presentation.slides.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid slide order" })),
        ));
    }

    let old_slides = presentation.slides.clone();
    presentation.slides = req
        .slide_order
        .iter()
        .filter_map(|&idx| old_slides.get(idx).cloned())
        .collect();

    presentation.updated_at = Utc::now();
    save_pres!(state, &user_id, &presentation);

    Ok(Json(SaveResponse {
        id: req.presentation_id,
        success: true,
        message: Some("Slides reordered".to_string()),
    }))
}

pub async fn handle_update_slide_notes<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<UpdateSlideNotesRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = write_scope!(&state, &req.presentation_id, &user);
    let mut presentation = load_pres!(state, &user_id, &req.presentation_id);

    if req.slide_index >= presentation.slides.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid slide index" })),
        ));
    }

    presentation.slides[req.slide_index].notes = Some(req.notes);
    presentation.updated_at = Utc::now();
    save_pres!(state, &user_id, &presentation);

    Ok(Json(SaveResponse {
        id: req.presentation_id,
        success: true,
        message: Some("Slide notes updated".to_string()),
    }))
}
