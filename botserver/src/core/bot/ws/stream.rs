mod answer_mode;
mod caps;
mod frames;
pub(crate) mod routing;
mod tool_call;
mod ttft;
mod turn;

use std::sync::Arc;

use axum::extract::ws::{Message, WebSocket};
use botcore::shared::state::AppState;
use futures_util::SinkExt;
use log::info;
use tokio::sync::mpsc;
use uuid::Uuid;

use crate::core::bot::runs::caps::RunBudget;

/// Sender half of the web socket that a turn writes to.
pub(super) type WsSink = futures_util::stream::SplitSink<WebSocket, Message>;

/// One LLM turn of a web-socket session.
pub struct LlmTurn<'a> {
    pub state: &'a Arc<AppState>,
    pub bot_uuid: Uuid,
    pub session_id: Uuid,
    pub user_id: Uuid,
    pub bot_name: &'a str,
    pub messages: &'a serde_json::Value,
    pub user_text: &'a str,
}

pub async fn process_llm_response(
    ws_sender: &mut WsSink,
    rx: &mut mpsc::Receiver<botlib::models::BotResponse>,
    turn: &LlmTurn<'_>,
) {
    let LlmTurn {
        state,
        bot_uuid,
        session_id,
        user_id,
        user_text,
        ..
    } = *turn;
    // #1620 — mark the reply as in flight for the whole function (including
    // tool calls) so the desktop shell never terminates mid-generation.
    let _desktop_activity = crate::core::desktop_activity::ActivityGuard::begin();

    // #1696 — opt-in per-run budget (tokens + wall clock).
    let caps = caps::resolve(state, bot_uuid, user_id);
    let budget = RunBudget::start(caps);

    let bot_llm_provider: Option<(Arc<dyn botlib::traits::LLMProvider>, String, String)> =
        match crate::core::bot::pipeline::enriched_llm::resolve_bot_llm_provider(
            state, bot_uuid, user_id, session_id, "auto",
        )
        .await
        {
            Ok(provider) => provider,
            Err(message) => {
                // #1654 — a subscription provider without a linked account must
                // tell the user what to do instead of silently using another key.
                let sm = state.session_manager.clone();
                if let Err(e) = sm.save_message(session_id, user_id, 2, &message.message, 2) {
                    log::warn!("stream: provider error reply persistence failed: {e}");
                }
                let err_resp = frames::error(turn, format!("<p>{}</p>", message));
                if let Err(e) = ws_sender.send(Message::Text(err_resp.to_string())).await {
                    log::warn!("stream: provider error frame send failed: {e}");
                }
                return;
            }
        };

    if answer_mode::try_handle(ws_sender, turn).await {
        return;
    }

    // #3243/#4648 — deployment defaults come from Settings → Model for
    // platform-entitled orgs; other tenants use the keyless free endpoint.
    let settings = botcore::config::ConfigManager::new(state.conn.clone())
        .platform_model_settings(&bot_uuid);
    let fallback_key = settings.key;
    let fallback_model = settings.model;
    info!(
        "stream: bot_llm_provider.is_some={}, fallback_key_len={}",
        bot_llm_provider.is_some(),
        fallback_key.len()
    );
    match bot_llm_provider.or_else(|| {
        state
            .llm_provider
            .clone()
            .map(move |p| (p, fallback_key.clone(), fallback_model.clone()))
    }) {
        Some((llm, llm_key, llm_model)) => {
            // #1948 — keep owned copies of the resolved provider so the title
            // task below survives the turn (`turn::run` consumes the originals).
            let title_provider = llm.clone();
            let title_key = llm_key.clone();
            let title_model = llm_model.clone();
            let result = turn::run(ws_sender, turn, llm, llm_key, llm_model, budget).await;
            if result.errored {
                // The classified error frame was sent and persisted by
                // `turn::run`; do not emit an empty final frame or overwrite
                // history with the empty response.
                return;
            }

            // #1635 — drain the sources for this turn. The frame below is the
            // only place the renderer reads `citations` from, so an empty vec
            // here means the answer was produced without live sources.
            let citations = {
                let mut pending = state.pending_citations.lock().await;
                pending
                    .remove(&session_id.to_string())
                    .map_or_else(Default::default, |v| v)
            };

            let final_resp = frames::final_frame(
                turn,
                result.final_content.clone(),
                result.reasoning.trim(),
                citations,
            )
            .await;
            if ws_sender
                .send(Message::Text(final_resp.to_string()))
                .await
                .is_err()
            {
                let mut pending = state.pending_stream_responses.lock().await;
                pending.insert(session_id.to_string(), result.final_content);
            }

            if !result.capped
                && tool_call::maybe_execute(ws_sender, rx, turn, &result.full_response).await
            {
                return;
            }

            {
                // #2562 — persist reasoning alongside the message.
                let store_content = if result.reasoning.trim().is_empty() {
                    result.full_response.clone()
                } else {
                    crate::core::bot::pipeline::llm::message_meta::encode(
                        &result.full_response,
                        &crate::core::bot::pipeline::llm::message_meta::MessageMeta {
                            reasoning: result.reasoning.trim().to_string(),
                            ..Default::default()
                        },
                    )
                };
                let sm = state.session_manager.clone();
                if let Err(e) = sm.save_message(session_id, user_id, 2, &store_content, 2) {
                    log::warn!("stream: final answer persistence failed: {e}");
                }
            }

            // #1948 — title the conversation from its first request with a
            // parallel, non-blocking LLM call. Only the first exchange is
            // considered, and an existing (possibly user-set) title is never
            // overwritten.
            let is_first_exchange = {
                let sm = state.session_manager.clone();
                sm.get_conversation_history(session_id, user_id, Some(3))
                    .map(|history| history.len() <= 2)
                    .unwrap_or(false)
            };
            if is_first_exchange && !user_text.trim().is_empty() {
                let state = Arc::clone(state);
                let user_text = user_text.to_string();
                tokio::spawn(async move {
                    let prompt = format!(
                        "Create a short conversation title (at most 6 words, no quotes, \
                         no trailing period) for this first user request:\n{user_text}"
                    );
                    let messages = serde_json::json!([{ "role": "user", "content": prompt }]);
                    match title_provider
                        .generate(&user_text, &messages, &title_model, &title_key)
                        .await
                    {
                        Ok(title) => {
                            let cleaned: String = title
                                .trim()
                                .trim_matches('"')
                                .trim_matches('\'')
                                .replace('\n', " ")
                                .replace('\r', " ")
                                .chars()
                                .take(80)
                                .collect();
                            if !cleaned.trim().is_empty() {
                                let sm = state.session_manager.clone();
                                if let Err(e) =
                                    sm.ensure_title_from_message(session_id, user_id, &cleaned)
                                {
                                    log::warn!(
                                        "stream: conversation title persistence failed: {e}"
                                    );
                                }
                            }
                        }
                        Err(e) => log::debug!("conversation title generation failed: {e}"),
                    }
                });
            }
        }
        None => {
            info!("No LLM provider");
            let fallback = format!("Recebi: \"{}\"", user_text);
            {
                let sm = state.session_manager.clone();
                if let Err(e) = sm.save_message(session_id, user_id, 2, &fallback, 2) {
                    log::warn!("stream: fallback persistence failed: {e}");
                }
            }
            let resp = frames::fallback(turn, fallback).await;
            if let Err(e) = ws_sender.send(Message::Text(resp.to_string())).await {
                log::warn!("stream: fallback frame send failed: {e}");
            }
        }
    }
}
