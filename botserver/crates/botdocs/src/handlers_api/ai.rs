use crate::types::{
    AiRequest, AiResponse, DocsAiRequest, DocsAiResponse, SpellcheckCorrection, SpellcheckResponse,
};
use axum::extract::{Extension, State};
use axum::{http::StatusCode, response::IntoResponse, Json};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use std::sync::Arc;

use crate::state::DocState;

pub(super) fn settings_for(
    state: &DocState,
    user: Option<&AuthenticatedUser>,
) -> botcore::config::ModelSettings {
    let (org_id, privileged) = match user {
        Some(user) => (
            user.organization_id,
            user.metadata.contains_key("desktop_local")
                || user.is_super_admin()
                || (user.is_admin() && user.organization_id.is_none()),
        ),
        None => (None, false),
    };
    botcore::config::ConfigManager::new((*state.pool).clone())
        .platform_model_settings_for_principal(org_id, privileged)
}

/// Where selected document text is processed. This is the same endpoint
/// `llm_complete` calls, so the consent notice can never advertise a different
/// destination from the one the text actually reaches (#3720).
///
/// Only the host is reported: never the path, the query or a credential.
pub fn processing_destination() -> serde_json::Value {
    let settings = botcore::config::ModelSettings::load();
    let (host, scope) = describe_processing_endpoint(&settings.url);
    serde_json::json!({
        "host": host,
        "scope": scope,
        "provider": settings.provider,
        "region": botcore::config::llm_region(),
        "model": settings.model,
    })
}

fn scope_of_ip(ip: std::net::IpAddr) -> &'static str {
    match ip {
        std::net::IpAddr::V4(v4) if v4.is_loopback() || v4.is_unspecified() => "machine",
        std::net::IpAddr::V4(v4) if v4.is_private() || v4.is_link_local() => "network",
        std::net::IpAddr::V6(v6) if v6.is_loopback() || v6.is_unspecified() => "machine",
        std::net::IpAddr::V6(v6)
            if (v6.segments()[0] & 0xfe00) == 0xfc00
                || (v6.segments()[0] & 0xffc0) == 0xfe80 =>
        {
            "network"
        }
        std::net::IpAddr::V4(_) | std::net::IpAddr::V6(_) => "external",
    }
}

fn scope_of_host(host: &str) -> &'static str {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    if let Ok(ip) = bare.parse::<std::net::IpAddr>() {
        return scope_of_ip(ip);
    }
    let name = bare.trim_end_matches('.').to_ascii_lowercase();
    if name == "localhost" || name.ends_with(".localhost") {
        return "machine";
    }
    let private_suffix = [".local", ".lan", ".internal", ".intranet", ".home.arpa"]
        .iter()
        .any(|suffix| name.ends_with(suffix));
    if !name.contains('.') || private_suffix {
        return "network";
    }
    "external"
}

/// Host and scope of the model endpoint, for the Docs AI consent notice.
pub fn describe_processing_endpoint(endpoint: &str) -> (Option<String>, &'static str) {
    let trimmed = endpoint.trim();
    if trimmed.is_empty() {
        return (None, "unknown");
    }
    match reqwest::Url::parse(trimmed) {
        Ok(url) => match url.host_str() {
            Some(host) => (Some(host.to_string()), scope_of_host(host)),
            None => (None, "unknown"),
        },
        Err(error) => {
            log::debug!("Docs AI endpoint is not a URL: {error}");
            (None, "unknown")
        }
    }
}

/// Calls the model chosen in **Settings → Model** with a system + user prompt
/// and returns the assistant text. Returns `Err(None)` when no model is
/// configured so callers can fall back to local logic. The `LLM_URL`,
/// `LLM_KEY` and `LLM_MODEL` process variables are no longer read (#3243):
/// Settings writes `gbo/llm` and the resolver below is the only reader.
async fn llm_complete(
    settings: &botcore::config::ModelSettings,
    system_prompt: &str,
    user_prompt: &str,
) -> Result<String, Option<String>> {
    let (llm_url, llm_key, llm_model) =
        (settings.url.clone(), settings.key.clone(), settings.model.clone());
    if llm_url.is_empty() {
        return Err(None); // LLM not configured — caller falls back
    }
    let model = if llm_model.is_empty() {
        "default".to_string()
    } else {
        llm_model
    };

    let contract_request = botcontracts::ai::InferenceRequest {
        operation_id: uuid::Uuid::new_v4().to_string(),
        tenant_id: "docs".to_string(),
        actor_id: "docs-ai".to_string(),
        model_hint: model.clone(),
        prompt_ref: "inline://docs-ai-prompt".to_string(),
        budget: botcontracts::ai::TokenBudget {
            max_input_tokens: 128_000,
            max_output_tokens: 4_096,
            deadline_ms: 60_000,
        },
        idempotency_key: uuid::Uuid::new_v4().to_string(),
        correlation_id: None,
    };
    contract_request
        .validate()
        .map_err(|error| Some(format!("Docs AI contract rejected request: {error}")))?;

    let body = serde_json::json!({
        "model": model,
        "messages": [
            { "role": "system", "content": system_prompt },
            { "role": "user", "content": user_prompt }
        ],
        "temperature": 0.3,
        "response_format": { "type": "json_object" }
    });

    let client = reqwest::Client::builder()
        .timeout(std::time::Duration::from_secs(60))
        .build()
        .map_err(|e| Some(format!("Failed to build LLM client: {e}")))?;

    let mut request = client
        .post(&llm_url)
        .header("x-opencode-session", uuid::Uuid::new_v4().to_string())
        .json(&body);
    if !llm_key.is_empty() {
        request = request.header("Authorization", format!("Bearer {llm_key}"));
    }
    let resp = request
        .send()
        .await
        .map_err(|e| Some(format!("LLM request failed: {e}")))?;

    if !resp.status().is_success() {
        let status = resp.status();
        let text = match resp.text().await {
            Ok(text) => text,
            Err(e) => {
                log::warn!("Docs AI: could not read LLM error response body: {e}");
                String::new()
            }
        };
        return Err(Some(format!("LLM API returned {status}: {text}")));
    }

    let result: serde_json::Value = resp
        .json()
        .await
        .map_err(|e| Some(format!("Failed to parse LLM response: {e}")))?;

    let content = result["choices"][0]["message"]["content"]
        .as_str()
        .map(|s| s.to_string())
        .ok_or_else(|| Some("No content in LLM response".to_string()))?;

    // Some providers return JSON-wrapped text; unwrap the common shapes.
    let parsed: serde_json::Value = match serde_json::from_str(&content) {
        Ok(value) => value,
        Err(_) => serde_json::Value::Null,
    };
    if let Some(text) = parsed["response"].as_str() {
        return Ok(text.to_string());
    }
    if let Some(text) = parsed["result"].as_str() {
        return Ok(text.to_string());
    }
    Ok(content)
}

fn fallback_docs_ai(command: &str) -> String {
    // No LLM configured (or the call failed): never claim an edit happened.
    // The editor shows this text in the AI result panel, so it must be honest
    // and tell the user what control to use instead.
    let guidance = if command.contains("summarize") || command.contains("summary") {
        "select the passage you want condensed and edit it down, or configure an LLM and retry."
    } else if command.contains("expand") || command.contains("longer") {
        "add the extra detail directly, or configure an LLM and retry."
    } else if command.contains("shorter") || command.contains("concise") {
        "trim the selection by hand, or configure an LLM and retry."
    } else if command.contains("formal") {
        "rewrite the tone manually, or configure an LLM and retry."
    } else if command.contains("casual") || command.contains("friendly") {
        "rewrite the tone manually, or configure an LLM and retry."
    } else if command.contains("grammar") || command.contains("fix") {
        "fix the text manually, or configure an LLM and retry."
    } else if command.contains("translate") {
        "translate the text manually, or configure an LLM and retry."
    } else if command.contains("improve") {
        "edit the selection manually, or configure an LLM and retry."
    } else if command.contains("simplify") {
        "simplify the selection manually, or configure an LLM and retry."
    } else if command.contains("bullet") || command.contains("list") {
        "use the toolbar list control, or configure an LLM and retry."
    } else if command.contains("help") {
        return "I can help you with:\n\u{2022} Summarize text\n\u{2022} Expand or shorten content\n\u{2022} Fix grammar\n\u{2022} Change tone (formal/casual)\n\u{2022} Translate text\n\u{2022} Convert to bullet points".to_string();
    } else {
        "try commands like 'summarize', 'make shorter', 'fix grammar', or 'make formal'."
    };
    format!(
        "AI is not available in this deployment, so the document was not changed. To {}",
        guidance
    )
}

pub async fn handle_docs_ai(
    State(state): State<Arc<DocState>>,
    user: Option<Extension<AuthenticatedUser>>,
    Json(req): Json<DocsAiRequest>,
) -> impl IntoResponse {
    let settings = settings_for(&state, user.as_ref().map(|Extension(user)| user));
    // The editor sends `{id, action, prompt}`; the natural-language `command`
    // is optional. Prefer the action when present so both payloads work.
    let command = match req.command.clone() {
        Some(command) => command,
        None => match req.action.clone() {
            Some(action) => action,
            None => String::new(),
        },
    }
    .to_lowercase();
    let selected = match req.selected_text.clone() {
        Some(text) => text,
        None => String::new(),
    };
    let text = req.text.clone().unwrap_or(selected);
    let prompt = match req.prompt.clone() {
        Some(prompt) => prompt,
        None => String::new(),
    };

    if (!text.trim().is_empty() || !prompt.trim().is_empty()) && !command.contains("help") {
        let is_translate = command.contains("translate");
        let system_prompt = if is_translate {
            "You are a professional translator. Translate the textual content of the given             document into the target language, faithfully preserving tone and meaning. The input may be             HTML or markdown: keep every tag, attribute, heading, list, bold/italic marker and overall             structure EXACTLY in place - translate only the human-readable text between tags/markers.             Return ONLY a JSON object with a single key \"response\" containing the translated document."
        } else {
            "You are an AI writing assistant embedded in a document editor. \
            Apply the user's requested edit to the provided text and return ONLY a JSON object \
            with a single key \"response\" containing the resulting text."
        };
        let instruction = if prompt.trim().is_empty() {
            command.clone()
        } else {
            prompt.clone()
        };
        let user_prompt = if is_translate {
            let lang = if instruction.split_whitespace().count() == 1 {
                instruction.clone()
            } else {
                "English".to_string()
            };
            format!("Translate this document into {lang}:\n\n{}", text)
        } else {
            format!("Command: {}\n\nText:\n{}", instruction, text)
        };
        match llm_complete(&settings, system_prompt, &user_prompt).await {
            Ok(result) => {
                return Json(DocsAiResponse {
                    response: result,
                    result: None,
                });
            }
            Err(Some(e)) => log::error!("Docs AI command failed, using fallback: {e}"),
            Err(None) => {}
        }
    }

    Json(DocsAiResponse {
        response: fallback_docs_ai(&command),
        result: None,
    })
}

fn fallback_ai(req: &AiRequest) -> AiResponse {
    // Without an LLM the only honest local operation is an extractive excerpt;
    // everything else must leave the text untouched and say so instead of
    // returning a fake rewrite/translation.
    let text = match req.selected_text.clone() {
        Some(text) => text,
        None => String::new(),
    };
    let (content, note) = match req.action.as_str() {
        "summarize" if text.len() > 200 => (
            format!(
                "Excerpt (first 200 characters): {}...",
                botlib::text::truncate_at_char_boundary(&text, 200)
            ),
            None,
        ),
        "summarize" => (text.clone(), None),
        _ => (
            text,
            Some("LLM unavailable — the selected text was left unchanged.".to_string()),
        ),
    };
    AiResponse {
        result: if note.is_some() {
            "unavailable".to_string()
        } else {
            "success".to_string()
        },
        content,
        error: note,
    }
}

async fn ai_action(
    settings: &botcore::config::ModelSettings,
    req: &AiRequest,
    system_prompt: &str,
    user_prompt: &str,
) -> AiResponse {
    match llm_complete(settings, system_prompt, user_prompt).await {
        Ok(content) => AiResponse {
            result: "success".to_string(),
            content,
            error: None,
        },
        Err(Some(e)) => {
            log::error!("Docs AI ({}) failed: {e}", req.action);
            let mut resp = fallback_ai(req);
            resp.error = Some(format!("LLM unavailable, using local fallback: {e}"));
            resp
        }
        Err(None) => fallback_ai(req),
    }
}

fn text_or_selected(req: &AiRequest) -> String {
    match req.selected_text.clone() {
        Some(text) => text,
        None => String::new(),
    }
}

pub async fn handle_ai_summarize(
    State(state): State<Arc<DocState>>,
    user: Option<Extension<AuthenticatedUser>>,
    Json(req): Json<AiRequest>,
) -> Result<Json<AiResponse>, (StatusCode, Json<serde_json::Value>)> {
    let settings = settings_for(&state, user.as_ref().map(|Extension(user)| user));
    let text = text_or_selected(&req);
    let system = "You are a summarization assistant. Summarize the given text concisely, \
        preserving the key facts. Return ONLY a JSON object with key \"response\" containing the summary.";
    let user = format!("Summarize this text:\n\n{}", text);
    Ok(Json(ai_action(&settings, &req, system, &user).await))
}

pub async fn handle_ai_expand(
    State(state): State<Arc<DocState>>,
    user: Option<Extension<AuthenticatedUser>>,
    Json(req): Json<AiRequest>,
) -> Result<Json<AiResponse>, (StatusCode, Json<serde_json::Value>)> {
    let settings = settings_for(&state, user.as_ref().map(|Extension(user)| user));
    let text = text_or_selected(&req);
    let system = "You are a writing assistant. Expand the given text with additional relevant \
        details and examples, keeping the original meaning. Return ONLY a JSON object with key \"response\".";
    let user = format!("Expand this text:\n\n{}", text);
    Ok(Json(ai_action(&settings, &req, system, &user).await))
}

pub async fn handle_ai_improve(
    State(state): State<Arc<DocState>>,
    user: Option<Extension<AuthenticatedUser>>,
    Json(req): Json<AiRequest>,
) -> Result<Json<AiResponse>, (StatusCode, Json<serde_json::Value>)> {
    let settings = settings_for(&state, user.as_ref().map(|Extension(user)| user));
    let text = text_or_selected(&req);
    let system = "You are a professional editor. Improve the given text: fix grammar, spelling, \
        clarity and flow while preserving meaning. Return ONLY a JSON object with key \"response\".";
    let user = format!("Improve this text:\n\n{}", text);
    Ok(Json(ai_action(&settings, &req, system, &user).await))
}

pub async fn handle_ai_simplify(
    State(state): State<Arc<DocState>>,
    user: Option<Extension<AuthenticatedUser>>,
    Json(req): Json<AiRequest>,
) -> Result<Json<AiResponse>, (StatusCode, Json<serde_json::Value>)> {
    let settings = settings_for(&state, user.as_ref().map(|Extension(user)| user));
    let text = text_or_selected(&req);
    let system =
        "You are a plain-language editor. Rewrite the given text more simply and concisely, \
        using everyday words. Return ONLY a JSON object with key \"response\".";
    let user = format!("Simplify this text:\n\n{}", text);
    Ok(Json(ai_action(&settings, &req, system, &user).await))
}

pub async fn handle_ai_translate(
    State(state): State<Arc<DocState>>,
    user: Option<Extension<AuthenticatedUser>>,
    Json(req): Json<AiRequest>,
) -> Result<Json<AiResponse>, (StatusCode, Json<serde_json::Value>)> {
    let settings = settings_for(&state, user.as_ref().map(|Extension(user)| user));
    let text = text_or_selected(&req);
    let lang = req
        .translate_lang
        .clone()
        .unwrap_or_else(|| "English".to_string());
    let system = "You are a professional translator. Translate the textual content of the given \
        document into the target language, faithfully preserving tone and meaning. The input may be \
        HTML or markdown: keep every tag, attribute, heading, list, bold/italic marker and overall \
        structure EXACTLY in place - translate only the human-readable text between tags/markers. \
        Return ONLY a JSON object with key \"response\" containing the translated document.";
    let user = format!("Translate this document into {lang}:\n\n{}", text);
    Ok(Json(ai_action(&settings, &req, system, &user).await))
}

pub async fn handle_ai_custom(
    State(state): State<Arc<DocState>>,
    user: Option<Extension<AuthenticatedUser>>,
    Json(req): Json<AiRequest>,
) -> Result<Json<AiResponse>, (StatusCode, Json<serde_json::Value>)> {
    let settings = settings_for(&state, user.as_ref().map(|Extension(user)| user));
    let text = text_or_selected(&req);
    let system =
        "You are an AI writing assistant. Apply the user's requested transformation to the \
        given text. Return ONLY a JSON object with key \"response\" containing the resulting text.";
    let user = format!("Request: {}\n\nText:\n{}", req.prompt, text);
    Ok(Json(ai_action(&settings, &req, system, &user).await))
}

pub async fn handle_ai_spellcheck(
    State(state): State<Arc<DocState>>,
    user: Option<Extension<AuthenticatedUser>>,
    Json(req): Json<AiRequest>,
) -> Result<Json<SpellcheckResponse>, (StatusCode, Json<serde_json::Value>)> {
    let settings = settings_for(&state, user.as_ref().map(|Extension(user)| user));
    let text = match req.selected_text.clone() {
        Some(text) => text,
        None => String::new(),
    };
    let text = if text.trim().is_empty() {
        req.prompt.clone()
    } else {
        text
    };
    if text.trim().is_empty() {
        return Ok(Json(SpellcheckResponse {
            corrections: Vec::new(),
            error: None,
        }));
    }
    let system = "You are a spelling and grammar checker. Return ONLY a JSON object with key \
        \"corrections\" containing an array of objects {\"from\": \"<exact original word or phrase>\", \
        \"to\": \"<corrected word or phrase>\"}. Include only words that are actually misspelled or \
        grammatically wrong. Do not change meaning or style. If nothing is wrong, return an empty array.";
    let user = format!("Check this text:\n\n{}", text);
    match llm_complete(&settings, system, &user).await {
        Ok(content) => {
            let parsed: serde_json::Value = match serde_json::from_str(&content) {
                Ok(value) => value,
                Err(_) => serde_json::Value::Null,
            };
            let mut corrections = Vec::new();
            if let Some(arr) = parsed.get("corrections").and_then(|v| v.as_array()) {
                for item in arr {
                    let from = item
                        .get("from")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    let to = item
                        .get("to")
                        .and_then(|v| v.as_str())
                        .unwrap_or("")
                        .trim()
                        .to_string();
                    if !from.is_empty() && from != to {
                        corrections.push(SpellcheckCorrection { from, to });
                    }
                }
            }
            Ok(Json(SpellcheckResponse {
                corrections,
                error: None,
            }))
        }
        Err(Some(e)) => Ok(Json(SpellcheckResponse {
            corrections: Vec::new(),
            error: Some(e),
        })),
        Err(None) => Ok(Json(SpellcheckResponse {
            corrections: Vec::new(),
            error: Some("LLM not configured".to_string()),
        })),
    }
}
