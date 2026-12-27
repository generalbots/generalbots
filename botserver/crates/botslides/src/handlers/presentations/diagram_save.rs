//! #4850 — atomic validation of diagram saves on the existing save route.

use std::collections::BTreeSet;

use axum::http::StatusCode;
use axum::Json;

use crate::diagram::DiagramError;
use crate::types::{validate_slide_diagrams, Presentation, Slide, SlideDiagramsUpdate};

fn rejection(error: DiagramError, slide: Option<usize>) -> (StatusCode, Json<serde_json::Value>) {
    let mut body = serde_json::json!({
        "error": error.to_string(),
        "code": error.code(),
        "retryable": false
    });
    if let Some(index) = slide {
        body["slide_index"] = serde_json::json!(index);
    }
    (StatusCode::UNPROCESSABLE_ENTITY, Json(body))
}

/// Rejects any invalid diagram on any slide before the deck is written.
pub(super) fn validate_slides(
    slides: &[Slide],
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    for (index, slide) in slides.iter().enumerate() {
        validate_slide_diagrams(&slide.diagrams).map_err(|error| rejection(error, Some(index)))?;
    }
    Ok(())
}

/// Applies every diagram update after all of them validate, so a duplicate or
/// dangling graph never leaves a partial save.
pub(super) fn apply_updates(
    slides: &mut [Slide],
    updates: Vec<SlideDiagramsUpdate>,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    let mut seen: BTreeSet<usize> = BTreeSet::new();
    for update in &updates {
        if !seen.insert(update.slide_index) {
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(serde_json::json!({
                    "error": format!("slide {} has more than one diagram update", update.slide_index),
                    "code": "duplicate-slide-update",
                    "slide_index": update.slide_index,
                    "retryable": false
                })),
            ));
        }
        if update.slide_index >= slides.len() {
            return Err((
                StatusCode::UNPROCESSABLE_ENTITY,
                Json(serde_json::json!({
                    "error": format!("slide {} does not exist", update.slide_index),
                    "code": "invalid-slide-index",
                    "slide_index": update.slide_index,
                    "retryable": false
                })),
            ));
        }
        validate_slide_diagrams(&update.diagrams)
            .map_err(|error| rejection(error, Some(update.slide_index)))?;
    }
    for update in updates {
        if let Some(slide) = slides.get_mut(update.slide_index) {
            slide.diagrams = update.diagrams;
        }
    }
    Ok(())
}

/// Applies one save request's slides and/or atomic diagram updates. Nothing is
/// changed on `presentation` unless every target diagram validates.
pub(super) fn apply_save_payload(
    presentation: &mut Presentation,
    requested_slides: Option<Vec<Slide>>,
    diagram_updates: Option<Vec<SlideDiagramsUpdate>>,
) -> Result<(), (StatusCode, Json<serde_json::Value>)> {
    if requested_slides.is_none() && diagram_updates.is_none() {
        return Ok(());
    }
    let mut slides = match requested_slides {
        Some(slides) => slides,
        None => presentation.slides.clone(),
    };
    if let Some(updates) = diagram_updates {
        apply_updates(&mut slides, updates)?;
    }
    validate_slides(&slides)?;
    presentation.slides = slides;
    Ok(())
}
