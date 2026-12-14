use std::sync::Arc;

use axum::extract::{Json, Path, State};
use axum::http::StatusCode;
use axum::Extension;
use botcore::shared::state::AppState;
use serde::Deserialize;
use serde_json::{json, Value};
use uuid::Uuid;

use super::shared::{
    ensure_user, err, err_db, first_bot_id, first_bot_id_for_org, is_desktop_local,
    provider_or_error, require_bot_admin, ApiError,
};
use crate::core::ai_accounts;
use crate::security::auth_api::types::AuthenticatedUser;

#[derive(Deserialize)]
pub struct UseForVibeBody {
    pub bot_id: Uuid,
    #[serde(default = "default_agent")]
    pub agent: String,
}

/// `use-for-chat` is the desktop wizard's "use this account in chat" action.
/// A multi-tenant caller must name the bot it administers; the desktop
/// single-user install may omit it and gets its own local default bot.
#[derive(Deserialize, Default)]
pub struct UseForChatBody {
    #[serde(default)]
    pub bot_id: Option<Uuid>,
}

fn default_agent() -> String {
    "agentic".to_string()
}

const VIBE_AGENTS: [&str; 3] = ["reasoning", "agentic", "fast"];

/// POST /api/ai-accounts/:provider/use-for-vibe
///
/// Assigns a linked subscription account to one Vibe agent slot. Only the
/// provider slug and model are written; the account token is resolved per run,
/// so no credential ever lands in the shared bot configuration.
pub async fn use_for_vibe(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    request_locale: botcore::i18n::RequestLocale,
    Path(provider): Path<String>,
    Json(body): Json<UseForVibeBody>,
) -> Result<Json<Value>, ApiError> {
    let locale = request_locale.locale();
    let provider = provider_or_error(locale, &provider)?;
    ensure_user(locale, &state, &user)?;
    if !VIBE_AGENTS.contains(&body.agent.as_str()) {
        return Err(err(
            locale,
            StatusCode::BAD_REQUEST,
            "error-ai-account-agent-invalid",
        ));
    }
    // #3640 — `bot_id` comes from the request body, so it is authorized
    // against the caller's tenant before any LLM key is written.
    require_bot_admin(locale, &state, &user, body.bot_id)?;
    let Some(linked) = ai_accounts::linked_account(&state.conn, user.user_id, provider) else {
        return Err(err(
            locale,
            StatusCode::CONFLICT,
            "error-ai-account-not-connected-vibe",
        ));
    };
    let model = ai_accounts::default_model(provider).to_string();
    let config = botcore::config::ConfigManager::new(state.conn.clone());
    let prefix = format!("vibe-llm-{}-", body.agent);
    for (key, value) in [
        (format!("{prefix}provider"), provider.to_string()),
        (format!("{prefix}model"), model.clone()),
    ] {
        config
            .set_config(&body.bot_id, &key, &value)
            .map_err(|error| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    }
    // Remove any credential/url from a previous provider in this slot.
    for key in [format!("{prefix}url"), format!("{prefix}key")] {
        if let Err(error) = config.set_config(&body.bot_id, &key, "") {
            log::warn!("ai accounts: cannot clear {key}: {error}");
        }
    }
    Ok(Json(json!({
        "success": true,
        "provider": provider,
        "model": model,
        "agent": body.agent,
        "account_email": linked.account_email,
        "plan": linked.plan,
    })))
}

/// POST /api/ai-accounts/:provider/use-for-chat
///
/// Selects a linked subscription as the bot's chat provider. Only provider and
/// model are written; any previous HTTP endpoint/key is cleared so the request
/// cannot accidentally use a different account.
pub async fn use_for_chat(
    State(state): State<Arc<AppState>>,
    Extension(user): Extension<AuthenticatedUser>,
    request_locale: botcore::i18n::RequestLocale,
    Path(provider): Path<String>,
    body: Option<Json<UseForChatBody>>,
) -> Result<Json<Value>, ApiError> {
    let locale = request_locale.locale();
    let provider = provider_or_error(locale, &provider)?;
    ensure_user(locale, &state, &user)?;
    let body = body.map(|Json(body)| body).unwrap_or_default();
    let Some(_linked) = ai_accounts::linked_account(&state.conn, user.user_id, provider) else {
        return Err(err(
            locale,
            StatusCode::CONFLICT,
            "error-ai-account-not-connected-chat",
        ));
    };
    // #3640 — never mutate the process-wide default bot from a user route.
    // A desktop single-user install may omit `bot_id` (its only tenant is the
    // local one); every other caller must either name a bot it administers or
    // is confined to the first bot of its own verified organization.
    let bot_id = match body.bot_id {
        Some(bot_id) => bot_id,
        None if is_desktop_local(&user) => first_bot_id(locale, &state)?,
        None => {
            let org_id = user
                .organization_id
                .filter(|org| !org.is_nil())
                .ok_or_else(|| err(locale, StatusCode::FORBIDDEN, "error-permission-denied"))?;
            first_bot_id_for_org(locale, &state, org_id)?
                .ok_or_else(|| err(locale, StatusCode::NOT_FOUND, "error-bot-not-found"))?
        }
    };
    require_bot_admin(locale, &state, &user, bot_id)?;
    let model = ai_accounts::default_model(provider).to_string();
    let config = botcore::config::ConfigManager::new(state.conn.clone());
    for (key, value) in [
        ("llm-provider".to_string(), provider.to_string()),
        ("llm-model".to_string(), model.clone()),
    ] {
        config
            .set_config(&bot_id, &key, &value)
            .map_err(|error| err_db(locale, StatusCode::INTERNAL_SERVER_ERROR, error))?;
    }
    for key in [
        "llm-url",
        "llm-key",
        "llm-model-fast",
        "llm-model-balanced",
        "llm-model-quality",
    ] {
        if let Err(error) = config.set_config(&bot_id, key, "") {
            log::warn!("ai accounts: cannot clear {key}: {error}");
        }
    }
    Ok(Json(json!({
        "success": true,
        "provider": provider,
        "model": model,
        "bot_id": bot_id,
    })))
}
