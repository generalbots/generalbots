use crate::state::PaperState;
use axum::{
    extract::State,
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    Json,
};
use serde_json::json;
use std::sync::Arc;

use super::auth::PaperUser;
use super::llm::call_llm;
use super::models::AiRequest;
use super::utils::{format_ai_response, format_error};

fn wants_json(headers: &HeaderMap) -> bool {
    headers
        .get(axum::http::header::ACCEPT)
        .and_then(|value| value.to_str().ok())
        .map(|value| value.contains("application/json"))
        .unwrap_or(false)
}

fn selected_text(payload: &AiRequest) -> String {
    payload
        .selected_text
        .clone()
        .or_else(|| payload.selected_text_alt.clone())
        .or_else(|| payload.text.clone())
        .unwrap_or_default()
        .trim()
        .to_string()
}

fn error_response(headers: &HeaderMap, status: StatusCode, key: &str, message: &str) -> Response {
    if wants_json(headers) {
        (
            status,
            Json(json!({ "ok": false, "error_key": key, "error": message })),
        )
            .into_response()
    } else {
        (status, Html(format_error(message))).into_response()
    }
}

async fn finish(
    state: &Arc<PaperState>,
    headers: &HeaderMap,
    system_prompt: &str,
    text: &str,
) -> Response {
    match call_llm(state, system_prompt, text).await {
        Ok(result) => {
            if wants_json(headers) {
                Json(json!({ "ok": true, "result": result })).into_response()
            } else {
                Html(format_ai_response(&result)).into_response()
            }
        }
        Err(error) => {
            log::warn!("paper ai unavailable: {error}");
            error_response(
                headers,
                StatusCode::SERVICE_UNAVAILABLE,
                "paper-ai-unavailable",
                "AI is not available right now. Check the model configuration and try again.",
            )
        }
    }
}

fn require_text(headers: &HeaderMap, text: &str, message: &str) -> Option<Response> {
    if text.is_empty() {
        Some(error_response(
            headers,
            StatusCode::BAD_REQUEST,
            "paper-ai-empty-selection",
            message,
        ))
    } else {
        None
    }
}

pub async fn handle_ai_summarize(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
    Json(payload): Json<AiRequest>,
) -> Response {
    log::debug!("paper ai request owner={}", user.owner_id());
    let text = selected_text(&payload);
    if let Some(response) = require_text(&headers, &text, "Please select some text to summarize.") {
        return response;
    }
    let prompt = "You are a helpful writing assistant. Summarize the following text concisely while preserving the key points. Provide only the summary without any preamble.";
    finish(&state, &headers, prompt, &text).await
}

pub async fn handle_ai_expand(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
    Json(payload): Json<AiRequest>,
) -> Response {
    log::debug!("paper ai request owner={}", user.owner_id());
    let text = selected_text(&payload);
    if let Some(response) = require_text(&headers, &text, "Please select some text to expand.") {
        return response;
    }
    let prompt = "You are a helpful writing assistant. Expand on the following text by adding more detail, examples, and context. Maintain the same style and tone. Provide only the expanded text without any preamble.";
    finish(&state, &headers, prompt, &text).await
}

pub async fn handle_ai_improve(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
    Json(payload): Json<AiRequest>,
) -> Response {
    log::debug!("paper ai request owner={}", user.owner_id());
    let text = selected_text(&payload);
    if let Some(response) = require_text(&headers, &text, "Please select some text to improve.") {
        return response;
    }
    let prompt = "You are a professional editor. Improve the following text by enhancing clarity, grammar, style, and flow while preserving the original meaning. Provide only the improved text without any preamble or explanation.";
    finish(&state, &headers, prompt, &text).await
}

pub async fn handle_ai_simplify(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
    Json(payload): Json<AiRequest>,
) -> Response {
    log::debug!("paper ai request owner={}", user.owner_id());
    let text = selected_text(&payload);
    if let Some(response) = require_text(&headers, &text, "Please select some text to simplify.") {
        return response;
    }
    let prompt = "You are a writing assistant specializing in plain language. Simplify the following text to make it easier to understand. Use shorter sentences, simpler words, and clearer structure. Provide only the simplified text without any preamble.";
    finish(&state, &headers, prompt, &text).await
}

pub fn language_name(code: &str) -> &'static str {
    match code {
        "es" => "Spanish",
        "fr" => "French",
        "de" => "German",
        "pt" | "pt-BR" => "Portuguese",
        "it" => "Italian",
        "zh" | "zh-CN" => "Chinese",
        "ja" => "Japanese",
        "ko" => "Korean",
        "ar" => "Arabic",
        "ru" => "Russian",
        "en" => "English",
        _ => "the target language",
    }
}

pub async fn handle_ai_translate(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
    Json(payload): Json<AiRequest>,
) -> Response {
    log::debug!("paper ai request owner={}", user.owner_id());
    let text = selected_text(&payload);
    if let Some(response) = require_text(&headers, &text, "Please select some text to translate.") {
        return response;
    }
    let lang = payload.translate_lang.unwrap_or_else(|| "es".to_string());
    let system_prompt = format!(
        "You are a professional translator. Translate the following text to {}. Provide only the translation without any preamble or explanation.",
        language_name(&lang)
    );
    finish(&state, &headers, &system_prompt, &text).await
}

pub async fn handle_ai_custom(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
    Json(payload): Json<AiRequest>,
) -> Response {
    log::debug!("paper ai request owner={}", user.owner_id());
    let text = selected_text(&payload);
    let prompt = payload.prompt.unwrap_or_default().trim().to_string();
    if let Some(response) = require_text(&headers, &text, "Please select some text first.") {
        return response;
    }
    if prompt.is_empty() {
        return error_response(
            &headers,
            StatusCode::BAD_REQUEST,
            "paper-ai-custom-required",
            "Please enter a custom AI command.",
        );
    }
    let system_prompt = format!(
        "You are a helpful writing assistant. The user wants you to: {}. Apply this to the following text and provide only the result without any preamble.",
        prompt
    );
    finish(&state, &headers, &system_prompt, &text).await
}

pub async fn handle_ai_tone(
    State(state): State<Arc<PaperState>>,
    user: PaperUser,
    headers: HeaderMap,
    Json(payload): Json<AiRequest>,
) -> Response {
    log::debug!("paper ai request owner={}", user.owner_id());
    let text = selected_text(&payload);
    if let Some(response) = require_text(&headers, &text, "Please select some text to adjust.") {
        return response;
    }
    let tone = payload.tone.unwrap_or_default();
    let tone_name = if tone.trim().is_empty() {
        "neutral".to_string()
    } else {
        tone
    };
    let system_prompt = format!(
        "You are a helpful writing assistant. Rewrite the following text in a {} tone while preserving the original meaning. Provide only the rewritten text without any preamble.",
        tone_name
    );
    finish(&state, &headers, &system_prompt, &text).await
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn language_names_cover_the_picker_values() {
        assert_eq!(language_name("pt-BR"), "Portuguese");
        assert_eq!(language_name("zh-CN"), "Chinese");
        assert_eq!(language_name("ja"), "Japanese");
        assert_eq!(language_name("xx"), "the target language");
    }

    #[test]
    fn selected_text_prefers_the_hyphenated_field_and_trims() {
        let payload = AiRequest {
            selected_text: Some("  hello  ".to_string()),
            selected_text_alt: Some("alt".to_string()),
            text: Some("text".to_string()),
            tone: None,
            prompt: None,
            translate_lang: None,
            document_id: None,
        };
        assert_eq!(selected_text(&payload), "hello");
    }
}
