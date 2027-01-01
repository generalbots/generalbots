use serde_json::{json, Value};

use super::LlmTurn;

/// #2624 — one redaction point for every bot-authored frame. Applied to final
/// answers and to streamed chunks so a secret is never rendered in the browser.
async fn dlp_outbound(turn: &LlmTurn<'_>, content: String) -> String {
    let content = botsecurity_core::dlp::redact_text(
        &content,
        botsecurity_core::dlp::ScanDirection::Outbound,
        Some(turn.user_id),
    )
    .await;
    // #2625 — same shared detector validates model output for leaks.
    botsecurity_core::prompt_security::scan_outbound(&content)
}

/// Error frame used when the turn cannot start.
/// #2360 — explicit structured failure markers so the UI can render retry
/// without inferring from prose.
pub(super) fn error(turn: &LlmTurn<'_>, content: String) -> Value {
    json!({
        "bot_id": turn.bot_uuid.to_string(),
        "user_id": turn.user_id.to_string(),
        "session_id": turn.session_id.to_string(),
        "channel": "web",
        "content": content,
        "message_type": 2, "is_complete": true,
        "is_error": true,
        "error": true,
        "retryable": true,
        "status": "failed",
        "turn_status": "failed",
        "suggestions": [], "switchers": [],
        "context_length": 0, "context_max_length": 0,
    })
}

/// Opening frame of a streaming turn, carrying the bot stylesheet when there
/// is one.
pub(super) fn init(turn: &LlmTurn<'_>, style_css: &str) -> Value {
    let mut init_msg = json!({
        "bot_id": turn.bot_uuid.to_string(),
        "user_id": turn.user_id.to_string(),
        "session_id": turn.session_id.to_string(),
        "channel": "web",
        "content": "",
        "message_type": 2,
        "is_complete": false,
        "thinking": false,
        "suggestions": [],
        "switchers": [],
        "context_length": 0,
        "context_max_length": 0,
    });
    if !style_css.is_empty() {
        init_msg["css"] = serde_json::Value::String(style_css.to_string());
    }
    init_msg
}

/// Keeps the socket warm while the provider has produced nothing yet.
pub(super) fn keepalive(turn: &LlmTurn<'_>, generating: bool) -> Value {
    json!({
        "bot_id": turn.bot_uuid.to_string(),
        "user_id": turn.user_id.to_string(),
        "session_id": turn.session_id.to_string(),
        "channel": "web",
        "content": "",
        "message_type": 2,
        "is_complete": false,
        "thinking": generating,
        "suggestions": [],
        "switchers": [],
        "context_length": 0,
        "context_max_length": 0,
    })
}

/// One content chunk of the answer.
pub(super) async fn chunk(turn: &LlmTurn<'_>, content: String) -> Value {
    let content = dlp_outbound(turn, content).await;
    json!({
        "bot_id": turn.bot_uuid.to_string(),
        "user_id": turn.user_id.to_string(),
        "session_id": turn.session_id.to_string(),
        "channel": "web",
        "content": content,
        "message_type": 2,
        "is_complete": false,
        "suggestions": [],
        "switchers": [],
        "citations": [],
        "context_length": 0,
        "context_max_length": 0,
    })
}

/// Closing frame: the renderer reads `citations` only from here.
pub(super) async fn final_frame(
    turn: &LlmTurn<'_>,
    content: String,
    reasoning: &str,
    citations: Vec<Value>,
) -> Value {
    let content = dlp_outbound(turn, content).await;
    json!({
        "bot_id": turn.bot_uuid.to_string(),
        "user_id": turn.user_id.to_string(),
        "session_id": turn.session_id.to_string(),
        "channel": "web",
        "content": content,
        "message_type": 2,
        "is_complete": true,
        "reasoning": reasoning,
        "suggestions": [],
        "switchers": [],
        "citations": citations,
        "context_length": 0,
        "context_max_length": 0,
    })
}

/// #2562 — classified LLM error with a stable code for the client.
///
/// #3279 — a local admission refusal adds typed `error_params` (reason,
/// class, queue depth, retry hint) so the shell can say the engine is busy
/// instead of claiming a generic failure.
pub(super) fn llm_error_content(
    turn: &LlmTurn<'_>,
    code: crate::core::bot::pipeline::llm::error_classify::LlmErrorCode,
) -> String {
    let locale = botcore::i18n::locale_for_user_pool(&turn.state.conn, turn.user_id);
    let translated = botcore::i18n::t(&locale, code.i18n_key());
    if translated.starts_with('[') && translated.ends_with(']') {
        code.safe_message().to_string()
    } else {
        translated
    }
}

pub(super) fn llm_error(
    turn: &LlmTurn<'_>,
    code: crate::core::bot::pipeline::llm::error_classify::LlmErrorCode,
    params: Option<Value>,
) -> Value {
    let mut frame = json!({
        "bot_id": turn.bot_uuid.to_string(),
        "user_id": turn.user_id.to_string(),
        "session_id": turn.session_id.to_string(),
        "channel": "web",
        "content": llm_error_content(turn, code),
        "message_type": 2, "is_complete": true,
        "is_error": true,
        "error": true,
        "error_code": code,
        "retryable": code.client_may_retry(),
        "status": "failed",
        "turn_status": "failed",
        "suggestions": [], "switchers": [],
        "context_length": 0, "context_max_length": 0,
    });
    if let Some(params) = params {
        frame["error_params"] = params;
    }
    frame
}

/// #3279 — queued / admitted status while the local engine's admission gate
/// holds this turn. A turn that is only waiting for a slot is never shown as
/// generating.
pub(super) fn queue_status(turn: &LlmTurn<'_>, notice: &botllm::admission::QueueNotice) -> Value {
    let (queued, depth, waited_ms) = match notice {
        botllm::admission::QueueNotice::Waiting { depth, .. } => (true, *depth, 0),
        botllm::admission::QueueNotice::Admitted { waited_ms, .. } => (false, 0, *waited_ms),
    };
    json!({
        "bot_id": turn.bot_uuid.to_string(),
        "user_id": turn.user_id.to_string(),
        "session_id": turn.session_id.to_string(),
        "channel": "web",
        "content": "",
        "message_type": 2,
        "is_complete": false,
        "thinking": !queued,
        "queued": queued,
        "queue_depth": depth,
        "queue_wait_ms": waited_ms,
        "suggestions": [], "switchers": [],
        "context_length": 0, "context_max_length": 0,
    })
}

/// Answer emitted when no LLM provider is configured.
pub(super) async fn fallback(turn: &LlmTurn<'_>, content: String) -> Value {
    let content = dlp_outbound(turn, content).await;
    json!({
        "bot_id": turn.bot_uuid.to_string(),
        "user_id": turn.user_id.to_string(),
        "session_id": turn.session_id.to_string(),
        "channel": "web",
        "content": content,
        "message_type": 2,
        "is_complete": true,
        "suggestions": [],
        "switchers": [],
        "context_length": 0,
        "context_max_length": 0,
    })
}
