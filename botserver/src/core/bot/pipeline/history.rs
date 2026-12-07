use std::sync::Arc;

use botcore::shared::state::AppState;
use uuid::Uuid;

use super::sink::ChannelSink;

/// Replays the session's conversation history as LLM messages, limited by the
/// bot's `history-limit` setting (default 10 turns, **Settings → Knowledge**).
/// Each message carries the record of what its turn received or did
/// (`turn_record`).
pub(super) async fn append_conversation_history(
    state: &Arc<AppState>,
    bot_uuid: Uuid,
    session_id: Uuid,
    user_id: Uuid,
    messages: &mut Vec<serde_json::Value>,
) {
    // Settings → Knowledge owns the turn budget (#3237): the stored value, else
    // the documented default. Neither the retired file nor the environment is
    // read, so a stray `HISTORY_LIMIT` cannot change what the model is sent.
    let history_limit = i64::from(
        botcore::kb::settings::retrieval_settings(bot_uuid, &state.conn).history_limit,
    );

    // The history read is blocking Diesel work; run it on the blocking pool so
    // a long conversation does not pin a runtime worker (#3280). The manager is
    // shared without a global lock, so other sessions keep streaming meanwhile.
    let history = botcoresession::run_session_task(&state.session_manager, move |manager| {
        manager.get_conversation_history_raw(session_id, user_id, Some(history_limit), None)
    })
    .await;
    if let Ok(history) = history {
        for (role, stored, _) in history.iter() {
            let content = super::turn_record::replay(role, stored);
            let api_role = match role.as_str() {
                "user" => "user",
                "assistant" | "bot" => "assistant",
                _ => "system",
            };
            messages.push(serde_json::json!({
                "role": api_role,
                "content": content
            }));
        }
    }
}

/// Empty streaming frame that flips the web composer into "streaming" mode
/// before the first LLM chunk arrives.
pub(super) async fn send_stream_start_marker(
    sink: &dyn ChannelSink,
    bot_uuid: Uuid,
    session_id: Uuid,
    user_id: Uuid,
) {
    if let Err(e) = sink
        .send_bot_response(&botlib::models::BotResponse {
            bot_id: bot_uuid.to_string(),
            user_id: user_id.to_string(),
            session_id: session_id.to_string(),
            channel: "web".to_string(),
            content: String::new(),
            message_type: botlib::message_types::MessageType::BOT_RESPONSE,
            stream_token: None,
            is_complete: false,
            suggestions: Vec::new(),
            switchers: Vec::new(),
            context_name: None,
            context_length: 0,
            context_max_length: 0,
            reasoning: String::new(),
        })
        .await
    {
        log::warn!("history: stream-start marker not delivered: {e}");
    }
}
