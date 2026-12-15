//! Prompt-to-deck handlers (#3095).
//!
//! Three endpoints own the generation surface:
//!
//! * `POST /api/slides/generate` — one prompt, one deck and one poster.
//! * `POST /api/slides/refine` — one refinement command against one deck.
//! * `GET  /api/slides/history` — the ordered history of one deck.
//!
//! Every write goes through the same owner/ACL gate the other Slides handlers
//! use, and every command is recorded in the deck history so a refinement is
//! visible after a reload. A generation or a refinement never touches the
//! presenter sessions: they are keyed by deck id and survive a slide change.

use crate::auth::SlidesUser;
use crate::deckgen::{
    append_history, apply_refinement, generate_deck_and_poster, history_entry, load_history,
    parse_prompt, DeckHistoryQuery, DeckHistoryResponse, DeckRequest, GenerateDeckRequest,
    GeneratedDeckResponse, RefineDeckRequest, RefineDeckResponse,
};
use crate::storage::{
    generate_presentation_id, load_presentation_by_id, save_presentation_to_drive, DriveOps,
};
use crate::SlidesState;
use axum::{
    extract::{Query, State},
    http::StatusCode,
    Json,
};
use chrono::Utc;
use std::sync::Arc;

fn server_error(context: &str, error: &str) -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::INTERNAL_SERVER_ERROR,
        Json(
            serde_json::json!({ "error": botsecurity_core::error_sanitizer::log_and_sanitize_json(error, context, None) }),
        ),
    )
}

/// `POST /api/slides/generate`.
pub async fn handle_generate_deck<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<GenerateDeckRequest>,
) -> Result<Json<GeneratedDeckResponse>, (StatusCode, Json<serde_json::Value>)> {
    let owner_id = user.owner_id().to_string();
    let ask = DeckRequest {
        prompt: req.prompt.clone(),
        page_count: req.page_count,
        audience: req.audience.clone(),
        theme: req.theme.clone(),
        name: req.name.clone(),
        poster: req.poster,
        seed: req.seed,
        model_outline: req.model_outline.clone(),
        identity: req.identity.clone(),
    };
    let artifacts = generate_deck_and_poster(&owner_id, &ask).map_err(|error| {
        // A typed refusal: nothing was built and nothing is saved below.
        log::warn!("slides generate refused the prompt: {error}");
        let detail = error.detail().map(str::to_string);
        let mut body = serde_json::json!({
            "error": error.message(),
            "code": error.code(),
        });
        if let (Some(detail), Some(fields)) = (detail, body.as_object_mut()) {
            fields.insert("detail".to_string(), serde_json::Value::String(detail));
        }
        (StatusCode::UNPROCESSABLE_ENTITY, Json(body))
    })?;

    if let Some(drive) = &state.drive {
        // An artifact without slides is a poster the caller skipped: nothing is
        // written for it, so the deck list stays clean.
        for deck in [&artifacts.deck, &artifacts.poster] {
            if deck.slides.is_empty() {
                continue;
            }
            save_presentation_to_drive(drive, &owner_id, deck)
                .await
                .map_err(|error| server_error("botslides::handlers::deckgen", &error))?;
        }
        let entry = history_entry(
            &artifacts.deck.id,
            &req.prompt,
            "slides.generate",
            &format!(
                "generated a {}-slide deck and a poster for {}",
                artifacts.deck.slides.len(),
                artifacts.spec.topic
            ),
            None,
        );
        append_history(drive, &owner_id, &entry)
            .await
            .map_err(|error| server_error("botslides::handlers::deckgen", &error))?;
        if !artifacts.poster.slides.is_empty() {
            let poster_entry = history_entry(
                &artifacts.poster.id,
                &req.prompt,
                "slides.generate",
                "poster generated from the same prompt",
                None,
            );
            append_history(drive, &owner_id, &poster_entry)
                .await
                .map_err(|error| server_error("botslides::handlers::deckgen", &error))?;
        }
    }

    let history = match &state.drive {
        Some(drive) => load_history(drive, &owner_id, &artifacts.deck.id).await,
        None => Vec::new(),
    };
    Ok(Json(GeneratedDeckResponse {
        deck: artifacts.deck,
        poster: artifacts.poster,
        spec: artifacts.spec,
        history,
    }))
}

/// `POST /api/slides/refine`.
pub async fn handle_refine_deck<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Json(req): Json<RefineDeckRequest>,
) -> Result<Json<RefineDeckResponse>, (StatusCode, Json<serde_json::Value>)> {
    let deck_id = req.presentation_id.trim().to_string();
    if deck_id.is_empty() || deck_id == "current" || deck_id == "new" {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(
                serde_json::json!({ "error": "A unique deck id is required; the 'current' sentinel cannot be refined" }),
            ),
        ));
    }
    let drive = state.drive.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "Drive not configured" })),
        )
    })?;

    // A collaborator with an editor grant may refine the owner's deck; a
    // viewer is refused with the same typed code the other handlers use.
    let scope = crate::access::resolve_deck_scope(&state, &deck_id, &user);
    if !scope.can_write() {
        return Err(crate::handlers::slides_acl_denied());
    }
    let storage_owner = scope.storage_owner.clone();

    let _deck_write = crate::deck_write::acquire(&state, &storage_owner, &deck_id).await?;
    let mut deck = load_presentation_by_id(drive, &storage_owner, &deck_id)
        .await
        .map_err(|error| {
            (
                StatusCode::NOT_FOUND,
                Json(botsecurity_core::error_sanitizer::log_and_sanitize_json(
                    &error,
                    "botslides::handlers::deckgen",
                    None,
                )),
            )
        })?;

    let brief = parse_prompt(&req.command);
    // A generated deck follows the identity; a refinement from the shell
    // carries the active snapshot so the deck keeps following it (#3169).
    // A deck with a designed theme keeps the theme it was given.
    let identity_theme = req.identity.as_ref().filter(|identity| {
        !identity.accent.trim().is_empty() && crate::identity::is_identity_theme(&deck.theme.name)
    });
    if let Some(identity) = identity_theme {
        deck.theme = identity.theme();
    }
    let outcome = apply_refinement(&mut deck, &req.command, req.slide_index, &brief);
    if outcome.applied {
        deck.updated_at = Utc::now();
        save_presentation_to_drive(drive, &storage_owner, &deck)
            .await
            .map_err(|error| server_error("botslides::handlers::deckgen", &error))?;
    }
    let entry = history_entry(
        &deck_id,
        &req.command,
        outcome.action,
        &outcome.summary,
        outcome.slide_index,
    );
    if let Err(error) = append_history(drive, &storage_owner, &entry).await {
        log::warn!("slides refine: history not written for {deck_id}: {error}");
    }
    let history = load_history(drive, &storage_owner, &deck_id).await;

    Ok(Json(RefineDeckResponse {
        deck,
        applied: outcome.applied,
        action: outcome.action.to_string(),
        summary: outcome.summary,
        history,
    }))
}

/// `GET /api/slides/history?presentation_id=...`.
pub async fn handle_deck_history<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Query(query): Query<DeckHistoryQuery>,
) -> Result<Json<DeckHistoryResponse>, (StatusCode, Json<serde_json::Value>)> {
    let deck_id = query.presentation_id.trim().to_string();
    if deck_id.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            Json(serde_json::json!({ "error": "presentation_id is required" })),
        ));
    }
    let drive = state.drive.as_ref().ok_or_else(|| {
        (
            StatusCode::SERVICE_UNAVAILABLE,
            Json(serde_json::json!({ "error": "Drive not configured" })),
        )
    })?;
    // Reading the history of a shared deck follows the deck's own read gate.
    let scope = crate::access::resolve_deck_scope(&state, &deck_id, &user);
    if !scope.can_read() {
        return Err(crate::handlers::slides_acl_denied());
    }
    let history = load_history(drive, &scope.storage_owner, &deck_id).await;
    Ok(Json(DeckHistoryResponse {
        presentation_id: deck_id,
        history,
    }))
}

/// Exported for the tests: a fresh deck id for a generated artifact.
pub fn fresh_deck_id() -> String {
    generate_presentation_id()
}

#[cfg(test)]
#[path = "deckgen_tests.rs"]
mod tests;
