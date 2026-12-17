//! `GET|PUT /api/ai-accounts/:provider/models` — the models a subscription
//! agent's CLI accepts, and which of them the chat menu offers.
//!
//! The PUT body carries only `enabled`: the person is always the
//! authenticated user, so a payload can never address another user's
//! switches (see `Owner` in `botsettings::model_config::agent_models`).

use std::sync::Arc;

use axum::extract::{Path, State};
use axum::http::StatusCode;
use axum::{Extension, Json};
use botcore::shared::state::AppState;
use botsettings::model_config::agent_models::{Snapshot, ToggleError};
use serde::Deserialize;
use serde_json::json;

use super::shared::{ensure_user, err, err_db, provider_or_error, ApiError};
use crate::core::ai_accounts;
use crate::core::ai_accounts::models as m;
use crate::security::auth_api::types::AuthenticatedUser;

#[derive(Debug, Deserialize)]
pub struct EnabledModelsBody {
    pub enabled: Vec<String>,
}

async fn models_for(
    locale: &botcore::i18n::Locale,
    pool: &botcore::shared::utils::DbPool,
    provider: &'static str,
    user_id: uuid::Uuid,
) -> Result<Vec<botagent::cli_models::CliModel>, ApiError> {
    if provider == ai_accounts::FREE {
        return Ok(m::router_catalog(pool, user_id));
    }
    let cli = m::cli_for(provider).ok_or_else(|| {
        err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-ai-account-unknown-provider",
        )
    })?;
    Ok(m::resolve_list(user_id, cli).await)
}

/// GET /api/ai-accounts/:provider/models
///
/// One body paints the Settings panel: the agent's own label, the default
/// model id, the on/total counters and one row per model with `enabled` and
/// `default` — no second round trip.
pub async fn list_models(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    request_locale: botcore::i18n::RequestLocale,
    Path(provider): Path<String>,
) -> Result<Json<Snapshot>, ApiError> {
    let locale = request_locale.locale();
    let provider = provider_or_error(locale, &provider)?;
    let list = models_for(locale, &state.conn, provider, user.user_id).await?;
    let enabled = m::enabled_for(&state.conn, user.user_id, provider);
    Ok(Json(m::snapshot(provider, &list, &enabled)))
}

/// PUT /api/ai-accounts/:provider/models
///
/// Validates each id against the agent's list, upserts the switches and
/// reads them back, so the answer is exactly what a reload shows. The same
/// payload twice leaves the same state.
pub async fn save_models(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    request_locale: botcore::i18n::RequestLocale,
    Path(provider): Path<String>,
    Json(body): Json<EnabledModelsBody>,
) -> Result<Json<Snapshot>, ApiError> {
    let locale = request_locale.locale();
    let provider = provider_or_error(locale, &provider)?;
    ensure_user(locale, &state, &user)?;
    let list = models_for(locale, &state.conn, provider, user.user_id).await?;
    let enabled = m::save_toggles(&state.conn, user.user_id, provider, &body.enabled, &list)
        .map_err(|error| match error {
            ToggleError::UnknownModel(model) => (
                StatusCode::BAD_REQUEST,
                Json(json!({ "error": format!("unknown model: {model}") })),
            ),
            ToggleError::Store(cause) => {
                err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, cause)
            }
        })?;
    Ok(Json(m::snapshot(provider, &list, &enabled)))
}
