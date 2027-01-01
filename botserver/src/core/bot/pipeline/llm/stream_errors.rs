//! Error frame construction for the LLM stream pipeline (#2562).
//!
//! Extracted from `stream.rs` to keep files under 450 lines.

use super::super::sink::ChannelSink;
use super::super::types::SessionIdentity;
use super::error_classify::LlmErrorCode;

/// Sends a classified LLM error frame to the client.
///
/// The frame carries stable error codes so the client renders the right card
/// with retry and settings buttons.
pub(crate) async fn send_classified_error(
    sink: &dyn ChannelSink,
    identity: &SessionIdentity<'_>,
    code: LlmErrorCode,
) {
    send_classified_error_with(sink, identity, code, None).await;
}

/// Persists the assistant error reply so a reload/history read shows the same
/// failed turn the person saw live (#4734). Best-effort: a persistence failure
/// is logged and the error frame is still delivered.
fn persist_error_reply(identity: &SessionIdentity<'_>, content: &str) {
    if content.trim().is_empty() {
        return;
    }
    let sm = identity.state.session_manager.clone();
    if let Err(error) = sm.save_message(identity.session_id, identity.user_id, 2, content, 2) {
        log::warn!("LLM error reply not persisted: {error}");
    }
}

/// Sends a classified error frame with typed `error_params` (a local admission
/// refusal carries reason, class, queue depth and the retry hint).
pub(crate) async fn send_classified_error_with(
    sink: &dyn ChannelSink,
    identity: &SessionIdentity<'_>,
    code: LlmErrorCode,
    params: Option<serde_json::Value>,
) {
    let safe_msg = code.safe_message();
    let locale = botcore::i18n::locale_for_user_pool(&identity.state.conn, identity.user_id);
    let msg = {
        let translated = botcore::i18n::t(&locale, code.i18n_key());
        if translated.starts_with('[') && translated.ends_with(']') {
            safe_msg.to_string()
        } else {
            translated
        }
    };
    persist_error_reply(identity, &msg);
    let bot_uuid_s = identity.bot_uuid.to_string();
    let session_id_s = identity.session_id.to_string();
    let mut err_frame = serde_json::json!({
        "bot_id": bot_uuid_s,
        "user_id": identity.user_id.to_string(),
        "session_id": session_id_s,
        "channel": "web",
        "content": msg,
        "message_type": botlib::message_types::MessageType::BOT_RESPONSE,
        "is_complete": true,
        "is_error": true,
        "error": true,
        "error_code": code,
        "retryable": code.client_may_retry(),
        "status": "failed",
        "turn_status": "failed",
        "suggestions": [],
        "switchers": [],
        "context_length": 0,
        "context_max_length": 0,
    });
    if let Some(params) = params {
        err_frame["error_params"] = params;
    }
    if sink.supports_raw_frames() {
        if let Err(error) = sink.send_raw_json(&err_frame).await {
            log::error!("LLM error frame not delivered: {error}");
        }
    } else {
        let err_resp = botlib::models::BotResponse::new(
            bot_uuid_s,
            session_id_s,
            identity.user_id.to_string(),
            &msg,
            "web",
        );
        if let Err(error) = sink.send_bot_response(&err_resp).await {
            log::error!("LLM error response not delivered: {error}");
        }
    }
}

/// Sends a refusal error frame carrying a stable `error_code` and typed
/// `error_params` so the shell renders its own sentence.
///
/// When the refusal is unclassified (no code) the frame still carries
/// `is_error` / `turn_status` so the client shows the English fallback.
pub(super) async fn send_refusal_error(
    sink: &dyn ChannelSink,
    identity: &SessionIdentity<'_>,
    refusal: &super::refusal::RefusalError,
) {
    persist_error_reply(identity, &refusal.message);
    let bot_uuid_s = identity.bot_uuid.to_string();
    let session_id_s = identity.session_id.to_string();
    let mut frame = serde_json::json!({
        "bot_id": bot_uuid_s,
        "user_id": identity.user_id.to_string(),
        "session_id": session_id_s,
        "channel": "web",
        "content": refusal.message,
        "message_type": botlib::message_types::MessageType::BOT_RESPONSE,
        "is_complete": true,
        "is_error": true,
        "error": true,
        "retryable": false,
        "status": "failed",
        "turn_status": "failed",
        "suggestions": [],
        "switchers": [],
        "context_length": 0,
        "context_max_length": 0,
    });
    if let Some(code) = refusal.code {
        frame["error_code"] = serde_json::Value::String(code.to_string());
        let params: serde_json::Map<String, serde_json::Value> = refusal
            .params
            .iter()
            .map(|(k, v)| (k.to_string(), serde_json::Value::String(v.clone())))
            .collect();
        frame["error_params"] = serde_json::Value::Object(params);
    }
    if sink.supports_raw_frames() {
        if let Err(error) = sink.send_raw_json(&frame).await {
            log::error!("refusal frame not delivered: {error}");
        }
    } else {
        let err_resp = botlib::models::BotResponse::new(
            &bot_uuid_s,
            &session_id_s,
            identity.user_id.to_string(),
            &refusal.message,
            "web",
        );
        if let Err(error) = sink.send_bot_response(&err_resp).await {
            log::error!("refusal response not delivered: {error}");
        }
    }
}

/// Sends the refusal and ends the turn (no retry follows a refusal).
pub(super) async fn refuse(
    sink: &dyn ChannelSink,
    identity: &SessionIdentity<'_>,
    refusal: &super::refusal::RefusalError,
) -> super::super::types::PipelineResult<()> {
    send_refusal_error(sink, identity, refusal).await;
    Ok(())
}

/// Sends an empty-response error frame after all retries are exhausted.
pub(super) async fn send_empty_response_error(
    sink: &dyn ChannelSink,
    identity: &SessionIdentity<'_>,
) {
    let locale = botcore::i18n::locale_for_user_pool(&identity.state.conn, identity.user_id);
    let err_msg = super::llm_empty_message(&locale);
    let bot_uuid_s = identity.bot_uuid.to_string();
    let session_id_s = identity.session_id.to_string();
    let err_frame = serde_json::json!({
        "bot_id": bot_uuid_s,
        "user_id": identity.user_id.to_string(),
        "session_id": session_id_s,
        "channel": "web",
        "content": err_msg,
        "message_type": botlib::message_types::MessageType::BOT_RESPONSE,
        "is_complete": true,
        "is_error": true,
        "error": true,
        "retryable": true,
        "status": "failed",
        "turn_status": "failed",
        "suggestions": [],
        "switchers": [],
        "context_length": 0,
        "context_max_length": 0,
    });
    if sink.supports_raw_frames() {
        if let Err(error) = sink.send_raw_json(&err_frame).await {
            log::error!("empty-response notice not delivered: {error}");
        }
    } else {
        let err_resp = botlib::models::BotResponse::new(
            &bot_uuid_s,
            &session_id_s,
            identity.user_id.to_string(),
            &err_msg,
            "web",
        );
        if let Err(error) = sink.send_bot_response(&err_resp).await {
            log::error!("empty-response notice not delivered: {error}");
        }
    }
}

/// Sends a queued / admitted status frame while the local engine's admission
/// gate holds the turn (#3279). A turn that is only waiting for a slot must
/// never look like it is already generating.
pub(super) async fn send_queue_status(
    sink: &dyn ChannelSink,
    bot_uuid_s: &str,
    session_id_s: &str,
    user_id: uuid::Uuid,
    notice: &botllm::admission::QueueNotice,
) {
    if !sink.supports_raw_frames() {
        return;
    }
    let (queued, depth, waited_ms) = match notice {
        botllm::admission::QueueNotice::Waiting { depth, .. } => (true, *depth, 0),
        botllm::admission::QueueNotice::Admitted { waited_ms, .. } => (false, 0, *waited_ms),
    };
    let frame = serde_json::json!({
        "bot_id": bot_uuid_s,
        "user_id": user_id.to_string(),
        "session_id": session_id_s,
        "channel": "web",
        "content": "",
        "message_type": 2,
        "is_complete": false,
        // A queued turn is not generating yet. The client receives the
        // explicit `queued` state and only switches to thinking on admission.
        "thinking": !queued,
        "queued": queued,
        "queue_depth": depth,
        "queue_wait_ms": waited_ms,
        "suggestions": [],
        "switchers": [],
        "context_length": 0,
        "context_max_length": 0,
    });
    if let Err(error) = sink.send_raw_json(&frame).await {
        log::warn!("queue status frame not delivered: {error}");
    }
}
