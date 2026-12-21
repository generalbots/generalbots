//! AI assistant for the slide editor.
//!
//! #2923 — this endpoint never answers from a keyword table. It sends the
//! request to the model chosen in **Settings → Model** (the same contract the
//! Docs editor uses) and returns either the LLM's answer or an explicit
//! `503 ai_unavailable`. The caller receives a typed verb in
//! `action`/`data` when the model requests a deck mutation; the editor's verb
//! endpoints are the executors, this endpoint does not silently mutate a deck.

use crate::storage::DriveOps;
use crate::types::{SlidesAiRequest, SlidesAiResponse};
use crate::SlidesState;
use axum::{
    extract::{Extension, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    Json,
};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use serde::Deserialize;
use std::sync::Arc;
use std::time::Duration;

/// Typed verbs bound in `botserver/src/apps/commands/verb_endpoints/table/office_endpoints.rs`.
/// Only these may be returned as an executable `action`.
const ALLOWED_ACTIONS: &[&str] = &[
    "slides.slide.add",
    "slides.slide.delete",
    "slides.slide.duplicate",
    "slides.slide.notes",
    "slides.element.add",
    "slides.element.delete",
    "slides.media.add",
    "slides.theme.set",
    "slides.transition.set",
];

#[derive(Debug, Deserialize)]
struct LlmPayload {
    #[serde(default)]
    response: String,
    #[serde(default)]
    action: Option<String>,
    #[serde(default)]
    data: Option<serde_json::Value>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Unavailable {
    NotConfigured,
    Provider,
}

impl Unavailable {
    fn reason(self) -> &'static str {
        match self {
            Self::NotConfigured => "not_configured",
            Self::Provider => "provider_error",
        }
    }
}

/// The endpoint, credential and model chosen in **Settings → Model** for the
/// caller's scope (#3243/#4648). A deployment without a selection is "not
/// configured", which is not an error: the caller answers `503 ai_unavailable`.
fn llm_config(settings: &botcore::config::ModelSettings) -> Option<(String, String, String)> {
    let url = settings.url.trim().to_string();
    if url.is_empty() {
        return None;
    }
    let key = settings.key.trim().to_string();
    let model = if settings.model.trim().is_empty() {
        "default".to_string()
    } else {
        settings.model.trim().to_string()
    };
    Some((url, key, model))
}

/// Mirrors `botdocs/src/handlers_api/ai.rs::llm_complete`: OpenAI-compatible
/// chat completions with a system + user prompt and a Bearer key. Uses the
/// shared botlib HTTP client because this crate deliberately owns no HTTP dep.
async fn llm_complete(
    settings: &botcore::config::ModelSettings,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<String, Unavailable> {
    let (url, key, model) = llm_config(settings).ok_or(Unavailable::NotConfigured)?;
    let body = serde_json::json!({
        "model": model,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_prompt }
        ],
        "temperature": 0.3,
        "response_format": { "type": "json_object" }
    });
    let client =
        botlib::http_client::BotServerClient::with_timeout(Some(url), Duration::from_secs(60));
    let reply: serde_json::Value = if key.is_empty() {
        client.post("", &body).await.map_err(|e| {
            log::error!("Slides AI: LLM request failed: {e}");
            Unavailable::Provider
        })?
    } else {
        client.post_authorized("", &body, &key).await.map_err(|e| {
            log::error!("Slides AI: LLM request failed: {e}");
            Unavailable::Provider
        })?
    };
    reply["choices"][0]["message"]["content"]
        .as_str()
        .map(str::to_string)
        .ok_or_else(|| {
            log::error!("Slides AI: LLM response has no message content");
            Unavailable::Provider
        })
}

fn system_prompt() -> String {
    format!(
        "You are an assistant embedded in a slide editor. Return ONLY a JSON object with a \
         string key \"response\" describing what you did or found. If the user asks for a deck \
         change, also set \"action\" to exactly one of these typed verbs: {}. Put the verb's \
         arguments in the object \"data\". Never claim an edit you did not request.",
        ALLOWED_ACTIONS.join(", ")
    )
}

fn clipped(value: &str, max: usize) -> &str {
    match value.char_indices().nth(max) {
        Some((offset, _)) => &value[..offset],
        None => value,
    }
}

fn user_prompt(req: &SlidesAiRequest) -> String {
    let mut prompt = format!(
        "Command: {}\nPresentation id: {}\nSlide index: {}",
        req.command,
        req.presentation_id.as_deref().unwrap_or(""),
        req.slide_index
            .map(|index| index.to_string())
            .unwrap_or_else(|| "unknown".to_string())
    );
    if let Some(title) = req.slide_title.as_deref().map(str::trim) {
        if !title.is_empty() {
            prompt.push_str(&format!("\nSlide title: {}", clipped(title, 240)));
        }
    }
    if let Some(content) = req.slide_content.as_deref().map(str::trim) {
        if !content.is_empty() {
            prompt.push_str(&format!("\nSlide content:\n{}", clipped(content, 4000)));
        }
    }
    prompt
}

/// Parses an LLM answer into the typed response DTO. A malformed envelope is
/// kept as a plain answer; an action outside the allowlist is stripped so it
/// can never be executed as a verb.
fn parse_llm_answer(content: &str, req: &SlidesAiRequest) -> SlidesAiResponse {
    let payload: LlmPayload = match serde_json::from_str(content) {
        Ok(payload) => payload,
        Err(_) => {
            return SlidesAiResponse {
                response: content.trim().to_string(),
                action: None,
                data: None,
            }
        }
    };
    let mut data = match payload.data {
        Some(value @ serde_json::Value::Object(_)) => Some(value),
        _ => None,
    };
    let action = match payload.action {
        Some(action) if ALLOWED_ACTIONS.contains(&action.as_str()) => Some(action),
        _ => None,
    };
    if let (Some(action), Some(serde_json::Value::Object(fields))) = (&action, &mut data) {
        if let Some(id) = req.presentation_id.as_deref() {
            fields
                .entry("presentation_id".to_string())
                .or_insert_with(|| serde_json::Value::String(id.to_string()));
        }
        if let (Some(index), Some(value)) = (req.slide_index, fields.get("slide_index")) {
            if value.is_null() {
                fields.insert("slide_index".to_string(), serde_json::json!(index));
            }
        }
        log::debug!("Slides AI typed action: {action}");
    } else {
        data = None;
    }
    SlidesAiResponse {
        response: payload.response,
        action,
        data,
    }
}

fn unavailable_body(reason: Unavailable) -> serde_json::Value {
    serde_json::json!({
        "error": "ai_unavailable",
        "reason": reason.reason()
    })
}

fn unavailable_response(reason: Unavailable) -> Response {
    (
        StatusCode::SERVICE_UNAVAILABLE,
        Json(unavailable_body(reason)),
    )
        .into_response()
}

pub async fn handle_slides_ai<D: DriveOps>(
    State(state): State<Arc<SlidesState<D>>>,
    user: Option<Extension<AuthenticatedUser>>,
    Json(req): Json<SlidesAiRequest>,
) -> Response {
    log::trace!(
        "Slides AI request (drive configured: {})",
        state.drive.is_some()
    );
    let user = user.map(|Extension(user)| user);
    let (org_id, privileged) = match user.as_ref() {
        Some(user) => (
            user.organization_id,
            user.metadata.contains_key("desktop_local")
                || user.is_super_admin()
                || (user.is_admin() && user.organization_id.is_none()),
        ),
        None => (None, false),
    };
    let settings = botcore::config::ConfigManager::new((*state.conn).clone())
        .platform_model_settings_for_principal(org_id, privileged);
    match llm_complete(&settings, &system_prompt(), &user_prompt(&req)).await {
        Ok(content) => Json(parse_llm_answer(&content, &req)).into_response(),
        Err(reason) => unavailable_response(reason),
    }
}

#[cfg(test)]
#[path = "ai_tests.rs"]
mod ai_tests;
