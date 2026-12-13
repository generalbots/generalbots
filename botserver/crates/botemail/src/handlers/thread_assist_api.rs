//! Contextual assistant endpoint for a conversation (#3486).
//!
//! The reader starts with an editable intent and reference, chooses which
//! messages are in scope, and gets an answer card that names the reference it
//! used. Access is resolved again here: ids outside the caller's thread are
//! dropped before any text is produced.

use axum::{
    extract::{Path, State},
    http::{HeaderMap, StatusCode},
    response::{Html, IntoResponse, Response},
    Json,
};
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use crate::models::{extract_user_from_session, AppState};
use crate::thread_assist::{answer, scope, AssistMode};
use crate::thread_followup::selected_messages;

pub struct AssistError(pub StatusCode, pub &'static str);

impl IntoResponse for AssistError {
    fn into_response(self) -> Response {
        (self.0, self.1).into_response()
    }
}

#[derive(Debug, Deserialize)]
pub struct AssistRequest {
    pub mode: String,
    #[serde(default)]
    pub intent: String,
    #[serde(default)]
    pub reference: String,
    #[serde(default)]
    pub message_ids: Vec<String>,
}

pub async fn thread_assist(
    State(state): State<Arc<AppState>>,
    headers: HeaderMap,
    Path(thread_id): Path<String>,
    Json(request): Json<AssistRequest>,
) -> Result<Html<String>, AssistError> {
    let user_id = extract_user_from_session(&headers)
        .map_err(|_| AssistError(StatusCode::UNAUTHORIZED, "Authentication required"))?;
    let thread_uuid = Uuid::parse_str(&thread_id)
        .map_err(|_| AssistError(StatusCode::NOT_FOUND, "Conversation not found"))?;
    let mode = AssistMode::parse(&request.mode)
        .ok_or(AssistError(StatusCode::BAD_REQUEST, "Unknown assistant mode"))?;
    let selected: Vec<Uuid> = request
        .message_ids
        .iter()
        .filter_map(|id| Uuid::parse_str(id).ok())
        .collect();
    let pool = state.pool.clone();
    let loaded = tokio::task::spawn_blocking(move || -> Result<_, String> {
        let (_summary, messages) = selected_messages(&pool, user_id, thread_uuid, &selected)?;
        Ok(scope(&messages, &selected))
    })
    .await
    .map_err(|error| {
        log::warn!("Thread assistant task failed: {error}");
        AssistError(StatusCode::INTERNAL_SERVER_ERROR, "Assistant unavailable")
    })?
    .map_err(|error| {
        log::warn!("Thread assistant refused: {error}");
        AssistError(StatusCode::NOT_FOUND, "Conversation not found")
    })?;

    if loaded.selected == 0 {
        return Ok(Html(result_html(
            mode,
            "",
            "",
            "No message was selected for this request.",
            false,
            thread_uuid,
        )));
    }
    let reference = if request.reference.trim().is_empty() {
        loaded.reference.clone()
    } else {
        request.reference.trim().to_string()
    };
    let intent = if request.intent.trim().is_empty() {
        mode.instruction().to_string()
    } else {
        request.intent.trim().to_string()
    };
    let (text, used_ai) = answer(&state, mode, &loaded, &intent, &reference).await;
    botlog::safe_info!("Mail thread assistant answer produced");
    Ok(Html(result_html(
        mode,
        &intent,
        &reference,
        &text,
        used_ai,
        thread_uuid,
    )))
}

fn escape(value: &str) -> String {
    botsecurity_core::validation::sanitize_html(value)
}

fn result_html(
    mode: AssistMode,
    intent: &str,
    reference: &str,
    text: &str,
    used_ai: bool,
    thread_id: Uuid,
) -> String {
    let mut rows = String::new();
    for line in text.lines() {
        if line.trim().is_empty() {
            continue;
        }
        rows.push_str(&format!("<p>{}</p>", escape(line)));
    }
    let mode_key = match mode {
        AssistMode::Ask => "mail-assist-mode-ask",
        AssistMode::Summarize => "mail-assist-mode-summarize",
        AssistMode::Commitments => "mail-assist-mode-commitments",
        AssistMode::Draft => "mail-assist-mode-draft",
    };
    let source = if used_ai {
        r#"<span class="mail-assist-source" data-i18n="mail-assist-ai">Written by the AI assistant — review before you use it.</span>"#
    } else {
        r#"<span class="mail-assist-source" data-i18n="mail-assist-offline">Built from the selected text without an AI provider.</span>"#
    };
    let use_button = if mode == AssistMode::Draft {
        format!(
            r#"<button type="button" class="btn-primary mail-assist-use" data-thread="{thread_id}" data-i18n="mail-assist-use-draft">Use as reply draft</button>"#
        )
    } else {
        String::new()
    };
    format!(
        r##"<div class="mail-assist-card" data-thread-id="{thread_id}" data-mode="{mode}"><div class="mail-assist-head"><strong data-i18n="{mode_key}">{mode_label}</strong>{source}</div><p class="mail-assist-intent"><span data-i18n="mail-assist-intent">Intent</span>: {intent}</p><p class="mail-assist-reference"><span data-i18n="mail-assist-reference">Reference</span>: {reference}</p><div class="mail-assist-body" tabindex="0">{rows}</div><div class="mail-assist-actions">{use_button}<button type="button" class="btn-secondary" onclick="this.closest('.mail-assist-card').remove()" data-i18n="action-close">Close</button></div><p class="mail-assist-disclaimer" data-i18n="mail-assist-disclaimer">AI text can be wrong. Check facts, names, dates and attachments before sending.</p></div>"##,
        thread_id = thread_id,
        mode = mode.as_str(),
        mode_key = mode_key,
        mode_label = mode_label(mode),
        source = source,
        intent = escape(intent),
        reference = escape(reference),
        rows = rows,
        use_button = use_button,
    )
}

fn mode_label(mode: AssistMode) -> &'static str {
    match mode {
        AssistMode::Ask => "Ask about thread",
        AssistMode::Summarize => "Summary",
        AssistMode::Commitments => "Commitments",
        AssistMode::Draft => "Draft reply",
    }
}
