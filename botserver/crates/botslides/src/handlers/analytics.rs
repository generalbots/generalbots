//! #4853 — aggregate-only Slides analytics and measurement settings handlers.

use crate::analytics::config::{
    measurement_config_for_state, parse_measurement_value, set_measurement,
};
use crate::analytics::summary::aggregate_for_deck;
use crate::analytics::store::clear_deck_events;
use crate::auth::SlidesUser;
use crate::storage::{load_presentation_by_id, DriveOps};
use crate::SlidesState;
use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::Json;
use std::sync::Arc;

fn owner_denied() -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::FORBIDDEN,
        Json(serde_json::json!({
            "error": "Only this deck's owner can read verified slide counts",
            "code": "slides_analytics_owner_only",
        })),
    )
}

fn db_unavailable() -> (StatusCode, Json<serde_json::Value>) {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(serde_json::json!({ "error": "Analytics storage unavailable" })),
    )
}

async fn owner_scope<D: DriveOps>(
    state: &Arc<SlidesState<D>>,
    deck_id: &str,
    user: &SlidesUser,
) -> Result<crate::access::DeckScope, (StatusCode, Json<serde_json::Value>)> {
    let scope = crate::access::resolve_deck_scope_with_own(state, deck_id, user).await;
    if !scope.role.trim().eq_ignore_ascii_case("owner") {
        return Err(owner_denied());
    }
    Ok(scope)
}

pub async fn handle_get_measurement<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Path(deck_id): Path<String>,
) -> Result<Json<crate::analytics::config::MeasurementConfig>, (StatusCode, Json<serde_json::Value>)> {
    let scope = owner_scope(&state, &deck_id, &user).await?;
    Ok(Json(measurement_config_for_state(
        &state,
        &deck_id,
        &scope.storage_owner,
    )))
}

pub async fn handle_set_measurement<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Path(deck_id): Path<String>,
    Json(body): Json<serde_json::Value>,
) -> Result<Json<crate::analytics::config::MeasurementConfig>, (StatusCode, Json<serde_json::Value>)> {
    let scope = owner_scope(&state, &deck_id, &user).await?;
    let (enabled, workspace_enabled, retention_days) = parse_measurement_value(&body);
    let current = measurement_config_for_state(&state, &deck_id, &scope.storage_owner);
    let enabled = enabled.unwrap_or(current.enabled);
    let mut conn = state.conn.get().map_err(|error| {
        log::warn!("slides measurement settings pool failed: {error}");
        db_unavailable()
    })?;
    let config = set_measurement(
        &mut conn,
        &deck_id,
        &scope.storage_owner,
        enabled,
        workspace_enabled,
        retention_days,
    )
    .map_err(|error| {
        log::warn!("slides measurement settings save failed: {error}");
        db_unavailable()
    })?;
    Ok(Json(config))
}

pub async fn handle_get_analytics<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Path(deck_id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let scope = owner_scope(&state, &deck_id, &user).await?;
    let slide_ids = if let Some(drive) = state.drive.as_ref() {
        match load_presentation_by_id(drive, &scope.storage_owner, &deck_id).await {
            Ok(deck) => Some(
                deck.slides
                    .iter()
                    .map(|slide| slide.id.clone())
                    .collect::<Vec<_>>(),
            ),
            Err(error) => {
                log::debug!("slides analytics deck read skipped for {deck_id}: {error}");
                None
            }
        }
    } else {
        None
    };
    let mut conn = state.conn.get().map_err(|error| {
        log::warn!("slides analytics aggregate pool failed: {error}");
        db_unavailable()
    })?;
    let payload = aggregate_for_deck(
        &mut conn,
        &deck_id,
        &scope.storage_owner,
        slide_ids.as_deref(),
    );
    Ok(Json(payload))
}

pub async fn handle_delete_analytics<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: SlidesUser,
    Path(deck_id): Path<String>,
) -> Result<Json<serde_json::Value>, (StatusCode, Json<serde_json::Value>)> {
    let scope = owner_scope(&state, &deck_id, &user).await?;
    let mut conn = state.conn.get().map_err(|error| {
        log::warn!("slides analytics cleanup pool failed: {error}");
        db_unavailable()
    })?;
    let deleted = clear_deck_events(&mut conn, &deck_id).map_err(|error| {
        log::warn!("slides analytics cleanup failed for {deck_id}: {error}");
        db_unavailable()
    })?;
    log::debug!(
        "slides analytics cleared for {deck_id} owner {}: {deleted} events",
        scope.storage_owner
    );
    Ok(Json(serde_json::json!({
        "success": true,
        "deleted": deleted,
    })))
}
