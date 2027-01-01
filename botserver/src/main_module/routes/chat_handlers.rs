use axum::{
    extract::{Query, State},
    http::StatusCode,
    response::{Html, IntoResponse, Json},
    routing::{get, post},
    Form, Router,
};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use botcore::shared::state::AppState;

mod chat_models_auth;

use chat_models_auth::{bot_visible_to_caller, chat_models_not_found, root_org_member};

#[derive(Debug, Deserialize)]
pub struct ChatModelsQuery {
    /// Bot name from the page the picker belongs to; the tier keys are per bot.
    pub bot: Option<String>,
    /// Compatibility alias used by sibling chat endpoints (`?bot_name=...`).
    pub bot_name: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct ChatMessageRequest {
    pub message: Option<String>,
    pub content: Option<String>,
    pub context: Option<String>,
    pub session_id: Option<String>,
}

#[derive(Debug, Deserialize)]
pub struct NewSessionRequest {
    pub title: Option<String>,
}

fn html_escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

fn render_bot_message(text: &str) -> String {
    format!(
        r#"<div class="message bot"><div class="message-content"><span class="sender">Bot</span><span class="text">{}</span></div></div>"#,
        html_escape(text).replace('\n', "<br>"),
    )
}

pub async fn handle_chat_message(
    State(state): State<Arc<AppState>>,
    Json(req): Json<ChatMessageRequest>,
) -> Result<Json<serde_json::Value>, (StatusCode, String)> {
    let message = req.message.unwrap_or(Default::default());
    let context = req.context.unwrap_or(Default::default());

    let trimmed = message.trim().to_string();
    if trimmed.is_empty() {
        return Err((
            StatusCode::BAD_REQUEST,
            "Please enter a message.".to_string(),
        ));
    }

    let (reply, is_error, retryable) = if let Some(llm) = state.llm_provider.clone() {
        let prompt = if context.is_empty() {
            format!(
                "You are a helpful assistant inside a General Bots workspace. \
                 Answer concisely.\n\nUser: {trimmed}"
            )
        } else {
            format!(
                "You are a helpful assistant. Current app context: {context}. \
                 Answer concisely.\n\nUser: {trimmed}"
            )
        };
        match llm.generate_simple(&prompt).await {
            Ok(answer) => (answer, false, false),
            Err(e) => {
                log::error!("Chat LLM error: {e}");
                (
                    "I'm sorry, I encountered an error while processing your message.".to_string(),
                    true,
                    true,
                )
            }
        }
    } else {
        (
            format!(
                "I received your message: {trimmed}. Configure an LLM provider to enable AI replies."
            ),
            true,
            false,
        )
    };

    let status = if is_error { "failed" } else { "ok" };
    let turn_status = if is_error { "failed" } else { "completed" };
    Ok(Json(serde_json::json!({
        "reply": reply,
        "message": reply,
        "is_error": is_error,
        "error": is_error,
        "retryable": retryable,
        "status": status,
        "turn_status": turn_status,
    })))
}

pub async fn handle_chat_message_htmx(
    State(state): State<Arc<AppState>>,
    Form(payload): Form<ChatMessageRequest>,
) -> impl IntoResponse {
    let message = payload
        .content
        .or(payload.message)
        .map_or_else(Default::default, |v| v)
        .trim()
        .to_string();

    if message.is_empty() {
        return Html(String::new());
    }

    let (reply, is_error) = if let Some(llm) = state.llm_provider.clone() {
        match llm
            .generate_simple(&format!(
                "You are a helpful assistant in a General Bots workspace. Answer concisely.\n\nUser: {message}"
            ))
            .await
        {
            Ok(answer) => (answer, false),
            Err(e) => {
                log::error!("Chat LLM error: {e}");
                (
                    "I'm sorry, I could not process that right now.".to_string(),
                    true,
                )
            }
        }
    } else {
        (
            "No LLM provider configured. Please set one up in bot settings.".to_string(),
            true,
        )
    };

    let mut html = render_bot_message(&reply);
    if is_error {
        // #2360 — explicit structured marker for failed HTMX turns.
        html = html.replacen(
            r#"<div class="message bot">"#,
            r#"<div class="message bot" data-gb-retryable="1" data-status="failed">"#,
            1,
        );
    }
    Html(html)
}

pub async fn handle_chat_context(
    Form(payload): Form<std::collections::HashMap<String, String>>,
) -> impl IntoResponse {
    let context_id = payload
        .get("context_id")
        .cloned()
        .map_or_else(Default::default, |v| v);
    Html(format!(
        "<span class=\"context-active\" data-context-id=\"{}\">Context set</span>",
        html_escape(&context_id)
    ))
}

pub async fn handle_new_session(Form(payload): Form<NewSessionRequest>) -> impl IntoResponse {
    let id = Uuid::new_v4();
    let title = payload
        .title
        .unwrap_or_else(|| "New conversation".to_string());
    let html = format!(
        r#"<div class="session-item active" id="session-{id}">
            <div class="session-info"><div class="session-name">{title}</div></div>
            <div class="session-meta"><span class="session-time">just now</span></div>
        </div>"#,
        id = id,
        title = html_escape(&title),
    );
    Html(html)
}

pub async fn handle_sessions_current_message(
    State(state): State<Arc<AppState>>,
    Form(payload): Form<ChatMessageRequest>,
) -> impl IntoResponse {
    let message = payload
        .content
        .or(payload.message)
        .map_or_else(Default::default, |v| v)
        .trim()
        .to_string();

    if message.is_empty() {
        return Html(String::new());
    }

    let (reply, is_error) = if let Some(llm) = state.llm_provider.clone() {
        match llm
            .generate_simple(&format!(
                "You are a helpful assistant in a General Bots workspace. Answer concisely.\n\nUser: {message}"
            ))
            .await
        {
            Ok(answer) => (answer, false),
            Err(e) => {
                log::error!("Chat LLM error: {e}");
                (
                    "I'm sorry, I could not process that right now.".to_string(),
                    true,
                )
            }
        }
    } else {
        (
            "No LLM provider configured. Please set one up in bot settings.".to_string(),
            true,
        )
    };

    let mut html = render_bot_message(&reply);
    if is_error {
        // #2360 — explicit structured marker for failed HTMX turns.
        html = html.replacen(
            r#"<div class="message bot">"#,
            r#"<div class="message bot" data-gb-retryable="1" data-status="failed">"#,
            1,
        );
    }
    Html(html)
}

pub fn configure_chat_routes() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/chat", post(handle_chat_message))
        .route("/api/chat/message", post(handle_chat_message_htmx))
        .route("/api/chat/context", post(handle_chat_context))
        .route("/api/chat/models", get(handle_chat_models))
        .route("/api/chat/sessions/new", post(handle_new_session))
        .route(
            "/api/sessions/current/message",
            post(handle_sessions_current_message),
        )
}

/// #1637 — reports the model behind each picker tier so the UI can label the
/// options honestly ("Fast · gpt-4o-mini" or "Fast · uses the default model")
/// instead of promising a trade-off the bot has not configured.
///
/// #2796 — the `bot` query param is now treated as an untrusted selector: it is
/// resolved to a real bot row and authorized against the caller's org set
/// before any per-bot LLM configuration is read. Foreign/unknown names yield
/// 404 instead of leaking another tenant's model and LLM destination.
pub async fn handle_chat_models(
    State(state): State<Arc<AppState>>,
    Query(query): Query<ChatModelsQuery>,
    req: axum::extract::Request,
) -> axum::response::Response {
    use botcore::shared::schema::{bots, user_organizations};
    use diesel::prelude::*;

    let extensions = req.extensions().clone();
    let requested = query
        .bot
        .or(query.bot_name)
        .unwrap_or_default()
        .trim()
        .to_string();

    let bot_uuid = if requested.is_empty() {
        // No selector: the global default bot, which carries no org boundary.
        Uuid::nil()
    } else {
        let mut conn = match state.conn.get() {
            Ok(conn) => conn,
            Err(e) => {
                log::warn!("chat models: database unavailable: {e}");
                return StatusCode::SERVICE_UNAVAILABLE.into_response();
            }
        };

        // #1289 — accept a slug as well as the display name.
        let record = bots::table
            .filter(
                bots::name
                    .eq(requested.as_str())
                    .or(bots::slug.eq(requested.as_str())),
            )
            .select((bots::id, bots::is_public, bots::org_id))
            .first::<(Uuid, bool, Uuid)>(&mut conn)
            .optional();

        let (bot_id, is_public, org_id) = match record {
            Ok(Some(row)) => row,
            Ok(None) => return chat_models_not_found(),
            Err(e) => {
                log::warn!("chat models: bot lookup failed: {e}");
                return chat_models_not_found();
            }
        };

        let user = extensions.get::<crate::security::auth_api::types::AuthenticatedUser>();
        let is_platform_admin = user.is_some_and(|u| u.is_super_admin())
            || user
                .and_then(|u| u.email.as_deref())
                .filter(|email| !email.is_empty())
                .is_some_and(|email| root_org_member(&mut conn, email));

        let caller_org_ids: Vec<Uuid> = match user {
            Some(u) if u.is_authenticated() => user_organizations::table
                .filter(user_organizations::user_id.eq(u.user_id))
                .select(user_organizations::org_id)
                .load::<Uuid>(&mut conn)
                .unwrap_or(Default::default()),
            _ => Vec::new(),
        };

        if !bot_visible_to_caller(is_platform_admin, is_public, Some(org_id), &caller_org_ids) {
            return chat_models_not_found();
        }
        bot_id
    };

    if crate::llm::sample_chat_fixture::active_for(&state, bot_uuid) {
        let model = crate::llm::sample_chat_fixture::MODEL_ID;
        return Json(serde_json::json!({
            "default_model": model,
            "destination": crate::llm::sample_chat_fixture::destination(),
            "fixture": true,
            "accounts": [],
            "subscriptions": [],
            "tiers": [
                {
                    "id": "auto",
                    "label": "Sample fixture",
                    "model": model,
                    "configured": true,
                    "inherits_default": true,
                    "tradeoff": "Deterministic sample fixture; no external model is called."
                },
                {
                    "id": "fast",
                    "label": "Fast",
                    "model": model,
                    "configured": true,
                    "inherits_default": true,
                    "tradeoff": "Same sample fixture model."
                },
                {
                    "id": "balanced",
                    "label": "Balanced",
                    "model": model,
                    "configured": true,
                    "inherits_default": true,
                    "tradeoff": "Same sample fixture model."
                },
                {
                    "id": "quality",
                    "label": "Quality",
                    "model": model,
                    "configured": true,
                    "inherits_default": true,
                    "tradeoff": "Same sample fixture model."
                }
            ],
        }))
        .into_response();
    }

    let cfg = botcore::config::ConfigManager::new(state.conn.clone());
    let fallback_settings = cfg.platform_model_settings(&bot_uuid);
    let mut default_model = cfg
        .get_config(&bot_uuid, "llm-model", Some(""))
        .map_or_else(
            |_| {
                log::warn!("defaulting after error at {}:{}", file!(), line!());
                Default::default()
            },
            |v| v,
        );
    if default_model.is_empty() {
        // #3243/#4648 — scoped Settings → Model fallback, never `LLM_MODEL`.
        default_model = fallback_settings.model.clone();
    }

    // The endpoint the turn will use: the bot's configuration, then the
    // scoped deployment default from Settings → Model.
    let endpoint = {
        let configured = cfg.get_config(&bot_uuid, "llm-url", Some("")).map_or_else(
            |_| {
                log::warn!("defaulting after error at {}:{}", file!(), line!());
                Default::default()
            },
            |v| v,
        );
        if configured.trim().is_empty() {
            fallback_settings.url.clone()
        } else {
            configured
        }
    };
    let destination = super::chat_destination::destination_json(&endpoint);

    let tier = |id: &str, label: &str, tradeoff: &str| {
        let key = format!("llm-model-{id}");
        let tier_model = cfg.get_config(&bot_uuid, &key, Some("")).map_or_else(
            |_| {
                log::warn!("defaulting after error at {}:{}", file!(), line!());
                Default::default()
            },
            |v| v,
        );
        let inherits_default = tier_model.trim().is_empty();
        let model = if inherits_default {
            default_model.clone()
        } else {
            tier_model
        };
        // A tier is selectable when it has a model of its own OR can inherit
        // the bot's default model. Disabling every tier except "auto" made the
        // picker unusable on single-model deployments.
        let configured = !model.trim().is_empty();
        serde_json::json!({
            "id": id,
            "label": label,
            "model": model,
            "configured": configured,
            "inherits_default": inherits_default,
            "tradeoff": tradeoff,
        })
    };

    // Models switched on in Settings > Modelo are platform/operator accounts;
    // unentitled tenants never see or resolve them (#4648).
    let show_platform_accounts = if bot_uuid.is_nil() {
        let user = extensions
            .get::<crate::security::auth_api::types::AuthenticatedUser>();
        user.is_some_and(|u| {
            u.metadata.contains_key("desktop_local")
                || u.is_super_admin()
                || (u.is_admin()
                    && u.organization_id
                        .map(|org| cfg.platform_llm_entitled_org(&org))
                        .unwrap_or(true))
        })
    } else {
        cfg.platform_llm_entitled(&bot_uuid)
    };
    let accounts = if show_platform_accounts {
        botsettings::model_config::accounts::chat_groups().await
    } else {
        Vec::new()
    };
    // Linked subscription agents with the models switched on for the menu.
    #[cfg(all(feature = "agent-vm", feature = "security"))]
    let subscriptions = crate::core::ai_accounts::models::chat_subscriptions(
        &state.conn,
        extensions
            .get::<crate::security::auth_api::types::AuthenticatedUser>()
            .map_or(Uuid::nil(), |user| user.user_id),
    );
    #[cfg(not(all(feature = "agent-vm", feature = "security")))]
    let subscriptions: Vec<serde_json::Value> = {
        drop(extensions);
        Vec::new()
    };

    Json(serde_json::json!({
        "default_model": default_model,
        "destination": destination,
        "accounts": accounts,
        "subscriptions": subscriptions,
        "tiers": [
            {
                "id": "auto",
                "label": "Auto",
                "model": default_model,
                "configured": true,
                "tradeoff": "Uses the bot's configured model."
            },
            tier("fast", "Fast", "cheapest, quick"),
            tier("balanced", "Balanced", "middle ground"),
            tier("quality", "Quality", "best, slower"),
        ],
    }))
    .into_response()
}
