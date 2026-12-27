//! Presenter pre-show disclosure (#4202).
//!
//! Lists transitions, builds, animations, media and original timing that the
//! static presenter surface cannot faithfully play, including timing/media
//! declarations preserved only inside an imported PowerPoint package.

use crate::auth::SlidesUser;
use crate::storage::{load_presentation_by_id, load_presentation_pptx_checked, DriveOps};
use crate::types::Presentation;
use crate::SlidesState;
use axum::{
    extract::{Query, State},
    http::StatusCode,
    Json,
};
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::sync::Arc;

/// One unsupported playback item in the presenter pre-show summary.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PresenterSummaryItem {
    pub slide: usize,
    #[serde(rename = "type", skip_serializing_if = "Option::is_none")]
    pub item_type: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub element: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub reasons: Vec<String>,
    #[serde(default)]
    pub preserved: bool,
}

/// Structured pre-show disclosure for presenter view (#4202).
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq)]
pub struct PresenterSummaryResponse {
    pub presentation_id: String,
    pub slides: usize,
    #[serde(default)]
    pub builds: Vec<PresenterSummaryItem>,
    #[serde(default)]
    pub animations: Vec<PresenterSummaryItem>,
    #[serde(default)]
    pub transitions: Vec<PresenterSummaryItem>,
    #[serde(default)]
    pub media: Vec<PresenterSummaryItem>,
    #[serde(default)]
    pub timing: Vec<PresenterSummaryItem>,
    pub static_fallback: bool,
}

fn supported_transition(kind: &str) -> bool {
    matches!(kind, "none" | "fade" | "wipe" | "push" | "cover" | "dissolve")
}

fn push_unique(list: &mut Vec<PresenterSummaryItem>, item: PresenterSummaryItem) {
    let duplicate = list.iter().any(|existing| {
        existing.slide == item.slide
            && existing.item_type == item.item_type
            && existing.element == item.element
    });
    if !duplicate {
        list.push(item);
    }
}

fn summary_item(
    slide: usize,
    item_type: Option<String>,
    element: Option<String>,
    reasons: Vec<String>,
    preserved: bool,
) -> PresenterSummaryItem {
    PresenterSummaryItem {
        slide,
        item_type,
        element,
        reasons,
        preserved,
    }
}

fn add_reason(reasons: &mut Vec<String>, reason: &str) {
    if !reasons.iter().any(|value| value == reason) {
        reasons.push(reason.to_string());
    }
}

/// Sums model effects and preserved-package timing/media into one disclosure.
pub fn summarize_presentation(
    presentation_id: &str,
    presentation: &Presentation,
    package: Option<&[u8]>,
) -> PresenterSummaryResponse {
    let mut summary = PresenterSummaryResponse {
        presentation_id: presentation_id.to_string(),
        slides: presentation.slides.len(),
        builds: Vec::new(),
        animations: Vec::new(),
        transitions: Vec::new(),
        media: Vec::new(),
        timing: Vec::new(),
        static_fallback: false,
    };
    for (index, slide) in presentation.slides.iter().enumerate() {
        if let Some(config) = &slide.transition_config {
            let kind = config.transition_type.trim().to_ascii_lowercase();
            let mut reasons = Vec::new();
            if kind.is_empty() || !supported_transition(&kind) {
                add_reason(&mut reasons, if kind.is_empty() { "unknown" } else { kind.as_str() });
            }
            if kind == "morph" {
                add_reason(&mut reasons, "morph");
            }
            if config.sound.is_some() {
                add_reason(&mut reasons, "sound");
            }
            if config.advance_after_time.unwrap_or(0.0) > 0.0 || !config.advance_on_click {
                add_reason(&mut reasons, "auto-advance");
                push_unique(
                    &mut summary.timing,
                    summary_item(
                        index,
                        Some("auto-advance".to_string()),
                        None,
                        vec!["preserved".to_string()],
                        true,
                    ),
                );
            }
            if !reasons.is_empty() {
                push_unique(
                    &mut summary.transitions,
                    summary_item(
                        index,
                        Some(if kind.is_empty() { "unknown".to_string() } else { kind }),
                        None,
                        reasons,
                        true,
                    ),
                );
            }
        } else if let Some(transition) = &slide.transition {
            let kind = transition.transition_type.trim().to_ascii_lowercase();
            if kind.is_empty() || !supported_transition(&kind) || kind == "morph" {
                let mut reasons = Vec::new();
                add_reason(&mut reasons, if kind.is_empty() { "unknown" } else { kind.as_str() });
                if kind == "morph" {
                    add_reason(&mut reasons, "morph");
                }
                push_unique(
                    &mut summary.transitions,
                    summary_item(
                        index,
                        Some(if kind.is_empty() { "unknown".to_string() } else { kind }),
                        None,
                        reasons,
                        true,
                    ),
                );
            }
        }
        for element in &slide.elements {
            for animation in &element.animations {
                let kind = animation.animation_type.trim().to_ascii_lowercase();
                let trigger = animation.trigger.trim().to_ascii_lowercase();
                let item_type = if kind.is_empty() { "animation".to_string() } else { kind.clone() };
                push_unique(
                    &mut summary.animations,
                    summary_item(
                        index,
                        Some(item_type),
                        Some(element.id.clone()),
                        vec!["static-fallback".to_string()],
                        true,
                    ),
                );
                if kind.contains("paragraph")
                    || kind.contains("build")
                    || trigger.contains("paragraph")
                    || trigger.contains("build")
                {
                    push_unique(
                        &mut summary.builds,
                        summary_item(
                            index,
                            Some(if kind.is_empty() { trigger.clone() } else { kind }),
                            Some(element.id.clone()),
                            Vec::new(),
                            true,
                        ),
                    );
                }
            }
            let element_type = element.element_type.trim().to_ascii_lowercase();
            if matches!(element_type.as_str(), "video" | "audio" | "iframe") {
                push_unique(
                    &mut summary.media,
                    summary_item(
                        index,
                        Some(element_type),
                        Some(element.id.clone()),
                        vec!["static-fallback".to_string()],
                        true,
                    ),
                );
            }
        }
        if let Some(media) = &slide.media {
            for item in media {
                let media_type = item.media_type.trim().to_ascii_lowercase();
                if media_type == "image" {
                    continue;
                }
                push_unique(
                    &mut summary.media,
                    summary_item(
                        index,
                        Some(if media_type.is_empty() { "media".to_string() } else { media_type }),
                        Some(item.id.clone()),
                        vec!["static-fallback".to_string()],
                        true,
                    ),
                );
            }
        }
    }
    if let Some(bytes) = package {
        if let Ok(parsed) = crate::ooxml::load_pptx_preserving(bytes) {
            for slide in &parsed.slides {
                let index = slide.index;
                let xml = crate::ooxml::read_part_text(bytes, &slide.part_name)
                    .ok()
                    .flatten()
                    .unwrap_or_default();
                let has_timing = xml.contains("<p:timing");
                let has_sound = xml.contains("<p:sndAc") || xml.contains("<a:snd");
                if has_timing
                    || !slide.timing.transitions.is_empty()
                    || !slide.timing.builds.is_empty()
                    || !slide.timing.effect_targets.is_empty()
                {
                    push_unique(
                        &mut summary.timing,
                        summary_item(
                            index,
                            Some("original".to_string()),
                            None,
                            vec!["preserved".to_string()],
                            true,
                        ),
                    );
                }
                if !slide.timing.builds.is_empty() {
                    push_unique(
                        &mut summary.builds,
                        summary_item(index, Some("build".to_string()), None, Vec::new(), true),
                    );
                }
                if !slide.timing.effect_targets.is_empty() || !slide.timing.timing_nodes.is_empty() {
                    push_unique(
                        &mut summary.animations,
                        summary_item(
                            index,
                            Some("timing".to_string()),
                            None,
                            vec!["preserved".to_string()],
                            true,
                        ),
                    );
                }
                for transition in &slide.timing.transitions {
                    let kind = transition
                        .effect
                        .clone()
                        .unwrap_or_else(|| "transition".to_string())
                        .trim()
                        .to_ascii_lowercase();
                    if !supported_transition(&kind) || kind == "morph" || has_sound
                        || transition.advance_on_click == Some(false)
                    {
                        let mut reasons = vec!["preserved".to_string()];
                        if kind == "morph" {
                            add_reason(&mut reasons, "morph");
                        }
                        if has_sound {
                            add_reason(&mut reasons, "sound");
                        }
                        if transition.advance_on_click == Some(false) {
                            add_reason(&mut reasons, "auto-advance");
                        }
                        push_unique(
                            &mut summary.transitions,
                            summary_item(index, Some(kind), None, reasons, true),
                        );
                    }
                }
                let media_markers = [
                    ("<a:videoFile", "video"),
                    ("<p:video", "video"),
                    ("<a:audioFile", "audio"),
                    ("<a:wavAudioFile", "audio"),
                    ("<p:audio", "audio"),
                    ("<a:quickTimeFile", "video"),
                    ("<p14:media", "media"),
                ];
                for (marker, media_type) in media_markers {
                    if xml.contains(marker) {
                        push_unique(
                            &mut summary.media,
                            summary_item(
                                index,
                                Some(media_type.to_string()),
                                None,
                                vec!["preserved".to_string()],
                                true,
                            ),
                        );
                    }
                }
            }
        }
    }
    summary.static_fallback = !summary.builds.is_empty()
        || !summary.animations.is_empty()
        || !summary.transitions.is_empty()
        || !summary.media.is_empty()
        || !summary.timing.is_empty();
    summary
}

pub async fn handle_get_presenter_summary<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Query(params): Query<HashMap<String, String>>,
) -> Result<Json<PresenterSummaryResponse>, (StatusCode, Json<serde_json::Value>)> {
    let presentation_id = match params
        .get("presentation_id")
        .or_else(|| params.get("id"))
        .map(|id| id.trim())
        .filter(|id| !id.is_empty())
    {
        Some(id) => id.to_string(),
        None => {
            return Err((
                StatusCode::BAD_REQUEST,
                Json(serde_json::json!({ "error": "Missing presentation_id" })),
            ));
        }
    };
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
                    "botslides::handlers::presenter",
                    None,
                )),
            )
        })?;
    let package = match load_presentation_pptx_checked(drive, &user_id, &presentation_id).await {
        Ok(bytes) => bytes,
        Err(error) => {
            log::warn!("slides presenter summary: preserved package read failed: {error}");
            None
        }
    };
    Ok(Json(summarize_presentation(
        &presentation_id,
        &presentation,
        package.as_deref(),
    )))
}

#[cfg(test)]
#[path = "presenter_summary_tests.rs"]
mod tests;
