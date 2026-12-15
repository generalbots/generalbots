//! Slide-level operations: add, delete, duplicate, reorder and notes.

use crate::auth::SlidesUser;
use crate::storage::{apply_slide_input, create_slide_with_layout, DriveOps};
use crate::types::{
    AddSlideRequest, DeckSlideInput, DeleteSlideRequest, DuplicateSlideRequest,
    ReorderSlidesRequest, SaveResponse, UpdateSlideNotesRequest,
};
use crate::SlidesState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use std::sync::Arc;
use uuid::Uuid;

fn generated_slide_id(owner: &str, deck: &str, key: Option<&str>)
    -> Result<Option<String>, (StatusCode, Json<serde_json::Value>)>
{
    let Some(key) = key else { return Ok(None); };
    if key.is_empty() || key.len() > 256 || key.chars().any(char::is_control) {
        return Err((StatusCode::BAD_REQUEST, Json(serde_json::json!({
            "error": "Invalid slide operation identifier",
        }))));
    }
    let identity = serde_json::json!(["gb.slides.generated-insert", owner, deck, key]);
    Ok(Some(Uuid::new_v5(&Uuid::NAMESPACE_OID, identity.to_string().as_bytes()).to_string()))
}

pub async fn handle_add_slide<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<AddSlideRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = write_scope!(&state, &req.presentation_id, &user);
    let generated_id = generated_slide_id(&user_id, &req.presentation_id, req.operation_id.as_deref())?;
    let anchor = generated_slide_id(&user_id, &req.presentation_id, req.after_operation_id.as_deref())?;
    if anchor.is_some() && (generated_id.is_none() || req.position.is_some() || anchor == generated_id) {
        return Err((StatusCode::BAD_REQUEST, Json(serde_json::json!({
            "error": "Invalid generated slide predecessor",
        }))));
    }

    let _deck_write = crate::deck_write::acquire(&state, &user_id, &req.presentation_id).await?;
    let mut presentation = load_pres!(state, &user_id, &req.presentation_id);

    if generated_id.as_ref().is_some_and(|id| presentation.slides.iter().any(|slide| &slide.id == id)) {
        return Ok(Json(SaveResponse {
            id: req.presentation_id,
            success: true,
            message: Some("Slide already saved".to_string()),
        }));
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

    let position = match anchor {
        Some(anchor) => presentation.slides.iter().position(|slide| slide.id == anchor)
            .map(|index| index + 1)
            .ok_or_else(|| (StatusCode::CONFLICT, Json(serde_json::json!({
                "code": "slides_predecessor_changed",
                "error": "The preceding generated slide is missing. Review the deck before retrying.",
            }))))?,
        None => req.position.unwrap_or(presentation.slides.len()).min(presentation.slides.len()),
    };
    presentation.slides.insert(position, new_slide);

    presentation.updated_at = Utc::now();
    save_pres!(state, &user_id, &presentation);

    Ok(Json(SaveResponse {
        id: req.presentation_id,
        success: true,
        message: Some("Slide added".to_string()),
    }))
}

pub async fn handle_delete_slide<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<DeleteSlideRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = write_scope!(&state, &req.presentation_id, &user);
    let _deck_write = crate::deck_write::acquire(&state, &user_id, &req.presentation_id).await?;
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
    let _deck_write = crate::deck_write::acquire(&state, &user_id, &req.presentation_id).await?;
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
    let _deck_write = crate::deck_write::acquire(&state, &user_id, &req.presentation_id).await?;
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
    let _deck_write = crate::deck_write::acquire(&state, &user_id, &req.presentation_id).await?;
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
