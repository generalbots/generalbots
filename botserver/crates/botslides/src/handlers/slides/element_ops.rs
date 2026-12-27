//! Element operations: add, update (including animations) and delete.

use super::wire::{presentation_id_of, slide_index_of, wire_element};
use crate::auth::SlidesUser;
use crate::collaboration::broadcast_slide_change;
use crate::storage::DriveOps;
use crate::types::{Animation, DeleteElementRequest, SaveResponse};
use crate::SlidesState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use std::sync::Arc;

#[path = "picture_ops.rs"]
mod picture_ops;
pub use picture_ops::preview_drive_png;

pub async fn handle_add_element<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(payload): Json<serde_json::Value>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let presentation_id = presentation_id_of(&payload);
    let slide_index = slide_index_of(&payload);
    let user_id = write_scope!(&state, &presentation_id, &user);
    if payload
        .pointer("/element/element_type")
        .or_else(|| payload.get("element_type"))
        .and_then(serde_json::Value::as_str)
        == Some("image")
    {
        return picture_ops::add(
            &state,
            &user,
            &payload,
            &user_id,
            &presentation_id,
            slide_index,
        )
        .await;
    }
    let mut presentation = load_pres!(state, &user_id, &presentation_id);

    if slide_index >= presentation.slides.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid slide index" })),
        ));
    }

    // Bare order payload: {elements: ["el_1", ...]} (the canvas posts the DOM
    // order after elements move); unknown ids keep their relative position.
    if let Some(order) = payload.get("elements").and_then(|value| value.as_array()) {
        let ids: Vec<String> = order
            .iter()
            .filter_map(|value| value.as_str().map(str::to_string))
            .collect();
        let slide = &mut presentation.slides[slide_index];
        slide.elements.sort_by_key(|element| {
            ids.iter()
                .position(|id| id == &element.id)
                .unwrap_or(usize::MAX)
        });
        presentation.updated_at = Utc::now();
        save_pres!(state, &user_id, &presentation);
        return Ok(Json(SaveResponse {
            id: presentation_id,
            success: true,
            message: Some("Slide order saved".to_string()),
        }));
    }

    let element = wire_element(&payload).ok_or_else(|| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "error": "element payload required" })),
        )
    })?;
    let element_id = element.id.clone();
    presentation.slides[slide_index].elements.push(element);
    presentation.updated_at = Utc::now();
    save_pres!(state, &user_id, &presentation);

    broadcast_slide_change(
        &presentation_id,
        &user_id,
        "User",
        "element_added",
        Some(slide_index),
        Some(&element_id),
        None,
    )
    .await;

    Ok(Json(SaveResponse {
        id: presentation_id,
        success: true,
        message: Some("Element added".to_string()),
    }))
}

pub async fn handle_update_element<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(payload): Json<serde_json::Value>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let presentation_id = presentation_id_of(&payload);
    let slide_index = slide_index_of(&payload);
    let user_id = write_scope!(&state, &presentation_id, &user);
    let mut presentation = load_pres!(state, &user_id, &presentation_id);

    if slide_index >= presentation.slides.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid slide index" })),
        ));
    }

    // The animation form posts action=add_animation without an element_type;
    // it used to fall through to wire_element and append an invisible 0×0
    // element while the animation was never stored.
    if payload.get("action").and_then(|value| value.as_str()) == Some("add_animation") {
        let element_id = payload
            .get("element_id")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        if element_id.is_empty() {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "element_id is required for an animation" })),
            ));
        }
        let animation = crate::types::Animation {
            animation_type: payload
                .get("animation_type")
                .and_then(|value| value.as_str())
                .unwrap_or("fade_in")
                .to_string(),
            trigger: payload
                .get("trigger")
                .and_then(|value| value.as_str())
                .unwrap_or("on_click")
                .to_string(),
            duration: payload
                .get("duration")
                .and_then(|value| value.as_f64())
                .unwrap_or(0.5),
            delay: payload
                .get("delay")
                .and_then(|value| value.as_f64())
                .unwrap_or(0.0),
            direction: payload
                .get("direction")
                .and_then(|value| value.as_str())
                .map(str::to_string),
        };
        let slide = &mut presentation.slides[slide_index];
        match slide.elements.iter_mut().find(|item| item.id == element_id) {
            Some(existing) => existing.animations.push(animation),
            None => {
                return Err((
                    StatusCode::NOT_FOUND,
                    Json(serde_json::json!({ "error": "Element not found" })),
                ))
            }
        }
        presentation.updated_at = Utc::now();
        save_pres!(state, &user_id, &presentation);
        return Ok(Json(SaveResponse {
            id: presentation_id.clone(),
            success: true,
            message: Some("Animation added".to_string()),
        }));
    }

    // The timeline replaces the whole ordered list so add, edit, reorder and
    // delete keep the playback order the user sees (#3410). `add_animation`
    // can only append, which would leave stale entries after a reorder.
    if payload.get("action").and_then(|value| value.as_str()) == Some("set_animations") {
        let element_id = payload
            .get("element_id")
            .and_then(|value| value.as_str())
            .unwrap_or("");
        if element_id.is_empty() {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "element_id is required for animations" })),
            ));
        }
        let animations = payload
            .get("animations")
            .and_then(|value| value.as_array())
            .map(|items| animations_from_payload(items))
            .unwrap_or_default();
        let slide = &mut presentation.slides[slide_index];
        match slide.elements.iter_mut().find(|item| item.id == element_id) {
            Some(existing) => existing.animations = animations,
            None => {
                return Err((
                    StatusCode::NOT_FOUND,
                    Json(serde_json::json!({ "error": "Element not found" })),
                ))
            }
        }
        presentation.updated_at = Utc::now();
        save_pres!(state, &user_id, &presentation);
        return Ok(Json(SaveResponse {
            id: presentation_id,
            success: true,
            message: Some("Animations saved".to_string()),
        }));
    }

    // Canvas drag/resize and inline text edits target an existing element
    // with a partial payload; merge those fields so the element type and
    // table/chart content survive instead of being rebuilt as a 0×0 shape.
    let partial_update =
        payload.get("element_type").is_none() && payload.get("element_id").is_some();
    if partial_update {
        let element_id = payload
            .get("element_id")
            .and_then(|value| value.as_str())
            .unwrap_or("")
            .to_string();
        let number = |key: &str| {
            payload
                .get(key)
                .and_then(|value| value.as_f64())
                .unwrap_or(0.0)
        };
        let slide = &mut presentation.slides[slide_index];
        if let Some(existing) = slide.elements.iter_mut().find(|item| item.id == element_id) {
            if payload.get("x").is_some() {
                existing.x = number("x");
            }
            if payload.get("y").is_some() {
                existing.y = number("y");
            }
            if payload.get("width").is_some() {
                existing.width = number("width");
            }
            if payload.get("height").is_some() {
                existing.height = number("height");
            }
            if payload.get("rotation").is_some() {
                existing.rotation = number("rotation");
            }
            if let Some(text) = payload.get("text").and_then(|value| value.as_str()) {
                existing.content.text = Some(text.to_string());
            }
            // #2184 — the formatting row edits the selected element's style.
            // Merge only the keys present so a colour change never wipes the
            // font size (or vice versa).
            if let Some(style) = payload.get("style").and_then(|value| value.as_object()) {
                let text = |key: &str| {
                    style
                        .get(key)
                        .and_then(|value| value.as_str())
                        .map(str::to_string)
                };
                let num = |key: &str| style.get(key).and_then(|value| value.as_f64());
                // #3877 — an empty value is the toolbar toggling the mark off.
                // Store no mark instead of a stale "normal"/"" the next render
                // would have to reinterpret.
                if let Some(value) = text("font_weight") {
                    existing.style.font_weight = if value.is_empty() { None } else { Some(value) };
                }
                if let Some(value) = text("font_style") {
                    existing.style.font_style = if value.is_empty() { None } else { Some(value) };
                }
                if let Some(value) = text("text_align") {
                    existing.style.text_align = Some(value);
                }
                if let Some(value) = text("color") {
                    existing.style.color = Some(value);
                }
                if let Some(value) = text("fill") {
                    existing.style.fill = Some(value);
                }
                if let Some(value) = text("font_family") {
                    existing.style.font_family = Some(value);
                }
                if let Some(value) = num("font_size") {
                    existing.style.font_size = Some(value);
                }
            }
            presentation.updated_at = Utc::now();
            save_pres!(state, &user_id, &presentation);
            return Ok(Json(SaveResponse {
                id: presentation_id.clone(),
                success: true,
                message: Some("Element updated".to_string()),
            }));
        }
    }
    let element = wire_element(&payload).ok_or_else(|| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "error": "element payload required" })),
        )
    })?;
    let element_id = element.id.clone();
    let slide = &mut presentation.slides[slide_index];
    if let Some(position) = slide
        .elements
        .iter()
        .position(|existing| existing.id == element.id)
    {
        slide.elements[position] = element;
    } else {
        slide.elements.push(element);
    }

    presentation.updated_at = Utc::now();
    save_pres!(state, &user_id, &presentation);

    broadcast_slide_change(
        &presentation_id,
        &user_id,
        "User",
        "element_updated",
        Some(slide_index),
        Some(&element_id),
        None,
    )
    .await;

    Ok(Json(SaveResponse {
        id: presentation_id,
        success: true,
        message: Some("Element updated".to_string()),
    }))
}

pub async fn handle_delete_element<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<DeleteElementRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = write_scope!(&state, &req.presentation_id, &user);
    let mut presentation = load_pres!(state, &user_id, &req.presentation_id);

    if req.slide_index >= presentation.slides.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid slide index" })),
        ));
    }

    presentation.slides[req.slide_index]
        .elements
        .retain(|e| e.id != req.element_id);
    presentation.updated_at = Utc::now();
    save_pres!(state, &user_id, &presentation);

    Ok(Json(SaveResponse {
        id: req.presentation_id,
        success: true,
        message: Some("Element deleted".to_string()),
    }))
}

/// Maps the timeline's animation objects onto the deck model. Durations arrive
/// in milliseconds (the editor works in ms), the stored `Animation` uses
/// seconds like the existing `add_animation` payload.
fn animations_from_payload(items: &[serde_json::Value]) -> Vec<Animation> {
    items
        .iter()
        .filter_map(|item| {
            let object = item.as_object()?;
            let text = |key: &str, fallback: &str| {
                object
                    .get(key)
                    .and_then(|value| value.as_str())
                    .unwrap_or(fallback)
                    .to_string()
            };
            let number = |key: &str| {
                object
                    .get(key)
                    .and_then(|value| value.as_f64())
                    .filter(|value| value.is_finite() && *value >= 0.0)
                    .unwrap_or(0.0)
            };
            Some(Animation {
                animation_type: text("animation_type", "fade"),
                trigger: text("trigger", "on_click"),
                duration: number("duration"),
                delay: number("delay"),
                direction: object
                    .get("direction")
                    .and_then(|value| value.as_str())
                    .map(str::to_string),
            })
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::animations_from_payload;

    #[test]
    fn ordered_effects_keep_their_playback_order() {
        let payload = serde_json::json!([
            { "animation_type": "wipe", "trigger": "on_click", "duration": 0.7, "delay": 0.0 },
            { "animation_type": "pulse", "trigger": "after_previous", "duration": 1.2, "delay": 0.25, "direction": "up" }
        ]);
        let items = payload
            .as_array()
            .map(|items| items.as_slice())
            .unwrap_or(&[]);
        let animations = animations_from_payload(items);
        assert_eq!(animations.len(), 2);
        assert_eq!(animations[0].animation_type, "wipe");
        assert_eq!(animations[1].animation_type, "pulse");
        assert_eq!(animations[1].trigger, "after_previous");
        assert_eq!(animations[1].direction.as_deref(), Some("up"));
    }

    #[test]
    fn malformed_entries_and_negative_numbers_fall_back_safely() {
        let payload = serde_json::json!([
            { "animation_type": "fade", "duration": -3, "delay": "slow" },
            "not-an-object"
        ]);
        let items = payload
            .as_array()
            .map(|items| items.as_slice())
            .unwrap_or(&[]);
        let animations = animations_from_payload(items);
        assert_eq!(animations.len(), 1);
        assert_eq!(animations[0].duration, 0.0);
        assert_eq!(animations[0].delay, 0.0);
        assert_eq!(animations[0].trigger, "on_click");
    }
}
