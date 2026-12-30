//! Element operations: add, update (including animations) and delete.

use super::guard_source_version;
use super::wire::{presentation_id_of, slide_index_of, wire_element};
use crate::auth::SlidesUser;
use crate::collaboration::broadcast_slide_change;
use crate::storage::DriveOps;
use crate::types::{presentation_revision, DeleteElementRequest, SaveResponse};
use crate::SlidesState;
use axum::extract::State;
use axum::http::StatusCode;
use axum::Json;
use chrono::Utc;
use std::sync::Arc;

fn check_expected_revision(
    payload: &serde_json::Value,
    presentation: &crate::types::Presentation,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    let expected = match payload.get("expected_revision") {
        Some(serde_json::Value::Number(value)) => value.as_u64(),
        Some(serde_json::Value::String(value)) => value.trim().parse::<u64>().ok(),
        _ => None,
    };
    let Some(expected) = expected else {
        return Ok(());
    };
    let current = presentation_revision(presentation);
    if expected == current {
        return Ok(());
    }
    Err((
        StatusCode::CONFLICT,
        Json(serde_json::json!({
            "error": "stale revision: the deck changed after this edit was created",
            "code": "stale_revision",
            "revision": expected,
            "current_revision": current
        })),
    ))
}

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
    check_expected_revision(&payload, &presentation)?;
    guard_source_version(&state, &user_id, &presentation).await?;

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
    {
        let slide = &presentation.slides[slide_index];
        if slide.elements.iter().any(|existing| existing.id == element_id) {
            return Err(timing_refusal("duplicate-target".to_string()));
        }
        if !element.animations.is_empty() {
            let mut probe = slide.clone();
            probe.elements.push(element.clone());
            crate::timing_validate::validate_slide_timeline(&probe)
                .map_err(timing_refusal)?;
        }
    }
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
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let presentation_id = presentation_id_of(&payload);
    let slide_index = slide_index_of(&payload);
    let user_id = write_scope!(&state, &presentation_id, &user);
    let mut presentation = load_pres!(state, &user_id, &presentation_id);
    check_expected_revision(&payload, &presentation)?;
    guard_source_version(&state, &user_id, &presentation).await?;

    if slide_index >= presentation.slides.len() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "Invalid slide index" })),
        ));
    }
    // #4845 — an explicit range edit carries the revision the editor selected
    // against; applying it to another revision would misplace run offsets.
    if let Some(selection) = super::wire::payload_text_run(&payload) {
        if let Some(expected) = selection.expected_revision {
            let current = presentation_revision(&presentation);
            if expected != current {
                return Err((
                    StatusCode::CONFLICT,
                    Json(serde_json::json!({
                        "error": "Stale text selection",
                        "code": "stale_revision",
                        "revision": expected,
                        "current_revision": current
                    })),
                ));
            }
        }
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
        {
            let slide = &presentation.slides[slide_index];
            if !slide.elements.iter().any(|item| item.id == element_id) {
                return Err((
                    StatusCode::NOT_FOUND,
                    Json(serde_json::json!({ "error": "Element not found" })),
                ));
            }
            crate::timing_validate::validate_animation(slide, element_id, &animation)
                .map_err(timing_refusal)?;
        }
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
        let revision = presentation_revision(&presentation);
        save_pres!(state, &user_id, &presentation);
        return Ok(Json(element_saved(
            presentation_id.clone(),
            "Animation added",
            revision,
        )));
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
        let animations = {
            let slide = &presentation.slides[slide_index];
            if !slide.elements.iter().any(|item| item.id == element_id) {
                return Err((
                    StatusCode::NOT_FOUND,
                    Json(serde_json::json!({ "error": "Element not found" })),
                ));
            }
            match payload.get("animations") {
                None | Some(serde_json::Value::Null) => Vec::new(),
                Some(serde_json::Value::Array(items)) => {
                    crate::timing_validate::parse_animations_payload(items, slide, element_id)
                        .map_err(timing_refusal)?
                }
                Some(_) => return Err(timing_refusal("malformed-encoding".to_string())),
            }
        };
        let slide = &mut presentation.slides[slide_index];
        if let Some(existing) = slide.elements.iter_mut().find(|item| item.id == element_id) {
            existing.animations = animations;
        } else {
            return Err((
                StatusCode::NOT_FOUND,
                Json(serde_json::json!({ "error": "Element not found" })),
            ));
        }
        presentation.updated_at = Utc::now();
        let revision = presentation_revision(&presentation);
        save_pres!(state, &user_id, &presentation);
        return Ok(Json(element_saved(
            presentation_id,
            "Animations saved",
            revision,
        )));
    }

    // #4847 — drag/resize of an imported group is an atomic translation of
    // every member child. The parent offset in the model is updated together
    // with the children and attached connectors so a save patches only the
    // persisted `p:grpSpPr/a:xfrm/a:off` value.
    if payload.get("action").and_then(|value| value.as_str()) == Some("move_group") {
        let moved = apply_group_move(&mut presentation, slide_index, &payload)?;
        let revision = presentation_revision(&presentation);
        save_pres!(state, &user_id, &presentation);
        return Ok(Json(serde_json::json!({
            "id": presentation_id,
            "success": true,
            "message": "Group moved",
            "model_revision": revision,
            "moved_children": moved
        })));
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
                crate::types::sync_paragraphs_from_text(&mut existing.content.paragraphs, text);
                existing.content.text_run = super::wire::text_run_selection(&payload);
            }
            if let Some(paragraphs) = payload.get("paragraphs").cloned().and_then(|value| {
                serde_json::from_value::<Vec<crate::types::TextParagraph>>(value).ok()
            }) {
                existing.content.paragraphs = paragraphs;
                if existing.content.text.is_none() {
                    let joined = existing
                        .content
                        .paragraphs
                        .iter()
                        .map(crate::types::TextParagraph::plain_text)
                        .collect::<Vec<_>>()
                        .join("\n");
                    existing.content.text = Some(joined);
                }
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
                if let Some(value) = num("line_height") {
                    existing.style.line_height = Some(value);
                    for paragraph in &mut existing.content.paragraphs {
                        paragraph.line_height = Some(value);
                    }
                }
                if let Some(value) = num("border_radius") {
                    existing.style.border_radius = Some(value);
                }
                if let Some(value) = num("font_scale") {
                    existing.style.font_scale = Some(value);
                }
                if let Some(value) = text("vertical_align") {
                    existing.style.vertical_align = Some(value);
                }
                if let Some(value) = style.get("bullet") {
                    if value.is_null() || value.as_bool() == Some(false) {
                        existing.style.bullet = None;
                    } else if let Some(value) = value.as_str() {
                        existing.style.bullet = if value.is_empty() {
                            None
                        } else {
                            Some(value.to_string())
                        };
                    } else if value.as_bool() == Some(true) {
                        existing.style.bullet = Some("•".to_string());
                    }
                    let next_bullet = existing.style.bullet.clone();
                    for paragraph in &mut existing.content.paragraphs {
                        paragraph.bullet = next_bullet.clone();
                        if next_bullet.is_none() {
                            paragraph.numbered = None;
                        } else if next_bullet.as_deref() == Some("auto") {
                            paragraph.numbered = Some(true);
                        }
                    }
                }
                let rtl = style.get("rtl").and_then(|value| {
                    value.as_bool().or_else(|| {
                        value.as_str().and_then(|text| match text {
                            "true" | "1" | "on" => Some(true),
                            "false" | "0" | "off" => Some(false),
                            _ => None,
                        })
                    })
                });
                if let Some(value) = rtl {
                    existing.style.rtl = Some(value);
                    for paragraph in &mut existing.content.paragraphs {
                        paragraph.rtl = Some(value);
                    }
                }
            }
            presentation.updated_at = Utc::now();
            let revision = presentation_revision(&presentation);
            save_pres!(state, &user_id, &presentation);
            return Ok(Json(element_saved(
                presentation_id.clone(),
                "Element updated",
                revision,
            )));
        }
    }
    let element = wire_element(&payload).ok_or_else(|| {
        (
            StatusCode::UNPROCESSABLE_ENTITY,
            Json(serde_json::json!({ "error": "element payload required" })),
        )
    })?;
    let element_id = element.id.clone();
    {
        let slide = &presentation.slides[slide_index];
        let position = slide
            .elements
            .iter()
            .position(|existing| existing.id == element.id);
        if position.is_none() && slide.elements.iter().any(|existing| existing.id == element.id) {
            return Err(timing_refusal("duplicate-target".to_string()));
        }
        if !element.animations.is_empty() {
            let mut probe = slide.clone();
            if let Some(position) = position {
                probe.elements[position] = element.clone();
            } else {
                probe.elements.push(element.clone());
            }
            crate::timing_validate::validate_slide_timeline(&probe)
                .map_err(timing_refusal)?;
        }
    }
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
    let revision = presentation_revision(&presentation);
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

    Ok(Json(element_saved(
        presentation_id,
        "Element updated",
        revision,
    )))
}

fn element_saved(
    presentation_id: String,
    message: &str,
    revision: u64,
) -> serde_json::Value {
    serde_json::json!({
        "id": presentation_id,
        "success": true,
        "message": message,
        "model_revision": revision
    })
}

pub async fn handle_delete_element<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<DeleteElementRequest>,
) -> Result<Json<SaveResponse>, (StatusCode, Json<serde_json::Value>)> {
    let user_id = write_scope!(&state, &req.presentation_id, &user);
    let mut presentation = load_pres!(state, &user_id, &req.presentation_id);
    guard_source_version(&state, &user_id, &presentation).await?;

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

fn apply_group_move(
    presentation: &mut crate::types::Presentation,
    slide_index: usize,
    payload: &serde_json::Value,
) -> Result<usize, (StatusCode, Json<serde_json::Value>)> {
    let number = |key: &str| payload.get(key).and_then(|value| value.as_f64());
    let (Some(dx), Some(dy)) = (number("dx"), number("dy")) else {
        return Err(group_refusal(
            StatusCode::UNPROCESSABLE_ENTITY,
            "non-finite-delta",
            "Group move requires finite dx and dy",
        ));
    };
    if !dx.is_finite() || !dy.is_finite() {
        return Err(group_refusal(
            StatusCode::UNPROCESSABLE_ENTITY,
            "non-finite-delta",
            "Group move requires finite dx and dy",
        ));
    }
    let group_key = match payload.get("group_id") {
        Some(serde_json::Value::String(value)) => value.trim().to_string(),
        Some(serde_json::Value::Number(value)) => value.to_string(),
        _ => String::new(),
    };
    if group_key.is_empty() {
        return Err(group_refusal(
            StatusCode::UNPROCESSABLE_ENTITY,
            "malformed-encoding",
            "group_id is required",
        ));
    }
    let slide = &mut presentation.slides[slide_index];
    let matches: Vec<usize> = slide
        .groups
        .iter()
        .enumerate()
        .filter(|(_, group)| group.id == group_key || group.shape_id.to_string() == group_key)
        .map(|(index, _)| index)
        .collect();
    if matches.len() > 1 {
        return Err(group_refusal(
            StatusCode::CONFLICT,
            "duplicate-id",
            "More than one group shares this id",
        ));
    }
    let Some(group_index) = matches.first().copied() else {
        return Err(group_refusal(
            StatusCode::NOT_FOUND,
            "unknown-group",
            "Group not found",
        ));
    };
    let group = slide.groups[group_index].clone();
    if group.nested
        || group.parent_id.is_some()
        || slide
            .groups
            .iter()
            .any(|candidate| candidate.parent_id.as_deref() == Some(group.id.as_str()))
    {
        return Err(group_refusal(
            StatusCode::UNPROCESSABLE_ENTITY,
            "nested-transform-unsupported",
            "Nested group translation is not supported",
        ));
    }
    if group.rotation != 0.0 || group.flip_h || group.flip_v {
        return Err(group_refusal(
            StatusCode::UNPROCESSABLE_ENTITY,
            "rotated-transform-unsupported",
            "Rotated or flipped group translation is not supported",
        ));
    }
    if group.children.is_empty() {
        return Err(group_refusal(
            StatusCode::UNPROCESSABLE_ENTITY,
            "empty-group",
            "Group has no editable children",
        ));
    }
    let mut seen = std::collections::BTreeSet::new();
    for child in &group.children {
        if !seen.insert(child.clone()) {
            return Err(group_refusal(
                StatusCode::CONFLICT,
                "duplicate-id",
                "Duplicate group child id",
            ));
        }
    }
    let member = |id: &str| id == group.id || group.children.iter().any(|child| child == id);
    let mut seen_connectors = std::collections::BTreeSet::new();
    let mut external_connector = false;
    for connector in &slide.connectors {
        if !seen_connectors.insert(connector.id.clone()) {
            return Err(group_refusal(
                StatusCode::CONFLICT,
                "duplicate-id",
                "Duplicate connector id",
            ));
        }
        let connector_in = connector.group_id.as_deref() == Some(group.id.as_str());
        for target in [connector.from_id.as_deref(), connector.to_id.as_deref()]
            .into_iter()
            .flatten()
        {
            let target_in = member(target);
            if (connector_in || target_in) && connector_in != target_in {
                external_connector = true;
            }
        }
    }
    if external_connector {
        return Err(group_refusal(
            StatusCode::UNPROCESSABLE_ENTITY,
            "external-connector",
            "A connector crosses the group boundary",
        ));
    }
    const MAX_UNITS: f64 = 1_000_000.0;
    const MAX_EMU: f64 = 1_000_000_000_000.0;
    const EMU_PER_POINT: f64 = 12_700.0;
    let dx_emu = dx * EMU_PER_POINT;
    let dy_emu = dy * EMU_PER_POINT;
    let new_off_x = group.off_emu[0] as f64 + dx_emu;
    let new_off_y = group.off_emu[1] as f64 + dy_emu;
    if !dx_emu.is_finite()
        || !dy_emu.is_finite()
        || !new_off_x.is_finite()
        || !new_off_y.is_finite()
        || new_off_x.abs() > MAX_EMU
        || new_off_y.abs() > MAX_EMU
        || (group.x + dx).abs() > MAX_UNITS
        || (group.y + dy).abs() > MAX_UNITS
        || !group.width.is_finite()
        || !group.height.is_finite()
    {
        return Err(group_refusal(
            StatusCode::UNPROCESSABLE_ENTITY,
            "overflow",
            "Group translation is out of range",
        ));
    }
    let child_ids: Vec<String> = group
        .children
        .iter()
        .filter(|id| slide.elements.iter().any(|element| element.id == **id))
        .cloned()
        .collect();
    if child_ids.is_empty() {
        return Err(group_refusal(
            StatusCode::UNPROCESSABLE_ENTITY,
            "empty-group",
            "Group has no editable children",
        ));
    }
    for id in &child_ids {
        let Some(element) = slide.elements.iter().find(|element| element.id == *id) else {
            continue;
        };
        if !element.x.is_finite()
            || !element.y.is_finite()
            || !element.width.is_finite()
            || !element.height.is_finite()
            || (element.x + dx).abs() > MAX_UNITS
            || (element.y + dy).abs() > MAX_UNITS
        {
            return Err(group_refusal(
                StatusCode::UNPROCESSABLE_ENTITY,
                "overflow",
                "Group translation is out of range",
            ));
        }
    }
    for element in &mut slide.elements {
        if child_ids.iter().any(|id| id == &element.id) {
            element.x += dx;
            element.y += dy;
        }
    }
    for connector in &mut slide.connectors {
        let connected = connector.group_id.as_deref() == Some(group.id.as_str())
            || [connector.from_id.as_deref(), connector.to_id.as_deref()]
                .into_iter()
                .flatten()
                .any(member);
        if connected {
            connector.x += dx;
            connector.y += dy;
        }
    }
    let moved = child_ids.len();
    let target = &mut slide.groups[group_index];
    target.x += dx;
    target.y += dy;
    target.off_emu = [
        new_off_x.round() as i64,
        new_off_y.round() as i64,
    ];
    presentation.updated_at = Utc::now();
    Ok(moved)
}

fn group_refusal(
    status: StatusCode,
    code: &str,
    message: &str,
) -> (StatusCode, Json<serde_json::Value>) {
    (
        status,
        Json(serde_json::json!({
            "success": false,
            "error": message,
            "code": code
        })),
    )
}

fn timing_refusal(code: String) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::UNPROCESSABLE_ENTITY,
        Json(serde_json::json!({
            "success": false,
            "error": code,
            "code": code,
            "retryable": false
        })),
    )
}

#[cfg(test)]
#[path = "element_ops_tests.rs"]
mod element_ops_tests;
