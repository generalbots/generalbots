//! The inbound route of the gateway's own transport (#3094).
//!
//! One webhook call carries a whole turn: the payload is normalised
//! ([`super::inbound`]), the bot pipeline answers it and the answer leaves
//! through the row's own send contract. The route is anonymous because a chat
//! platform posts from its own infrastructure; the handler proves the delivery
//! with the bot's outgoing-webhook token before it creates a session.
//!
//! Only a platform whose roster row sets `answers_inbound` reaches this handler;
//! every other channel is refused here instead of being admitted with a guessed
//! chat id.

use axum::extract::{Path, Query, State};
use axum::http::StatusCode;
use axum::Json;
use botcore::shared::state::AppState;
use serde_json::{json, Value};
use std::sync::Arc;

use super::adapter::AdapterRoute;
use super::credentials;
use super::inbound::{
    answers_inbound, authorize_delivery, normalize, DeliveryAuth, MATTERMOST, WEBHOOK_TOKEN_FIELD,
};
use super::platform::ConnectionState;
use super::turn::InboundTurn;
use super::DeliveryRequest;

/// Answers one inbound turn with the bot and sends the reply through the
/// row's delivery path, in one request.
///
/// The response reports what the gateway did: the conversation the turn landed
/// in, whether an answer was delivered, what the planner left out and why. A
/// platform retries a delivery it did not see accepted, and the per-turn guard
/// refuses the second answer, so a retry can never duplicate the reply.
pub(super) async fn webhook(
    State(state): State<Arc<AppState>>,
    Path(platform): Path<String>,
    Query(query): Query<super::routes::MatrixQuery>,
    Json(payload): Json<Value>,
) -> (StatusCode, Json<Value>) {
    let Some(bot_id) = super::routes::bot_from(&query.bot) else {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": "bot-required",
                "detail": "an inbound channel turn names its bot: ?bot=<uuid>",
            })),
        );
    };

    // Authenticity first: an unsigned POST must not even create a session, so
    // a stranger cannot fill the session table or drive the model under a
    // channel identity. The gate fails closed on an unconfigured token.
    let reader = credentials::ChannelCredentialReader::new(state.conn.clone());
    let expected = reader
        .read(&bot_id, WEBHOOK_TOKEN_FIELD)
        .unwrap_or_else(String::new);
    match authorize_delivery(&expected, payload.get("token").and_then(Value::as_str)) {
        DeliveryAuth::Verified => {}
        DeliveryAuth::Unconfigured => {
            botlog::safe_warn!(
                "gateway: {MATTERMOST} webhook for bot {bot_id} refused: {WEBHOOK_TOKEN_FIELD} is not configured"
            );
            return (
                StatusCode::SERVICE_UNAVAILABLE,
                Json(json!({
                    "error": "webhook-token-not-configured",
                    "detail": "write the outgoing webhook token to {WEBHOOK_TOKEN_FIELD} in the bot's Vault entry",
                })),
            );
        }
        DeliveryAuth::Mismatch => {
            botlog::safe_warn!(
                "gateway: {MATTERMOST} webhook for bot {bot_id} rejected: token missing or mismatched"
            );
            return (
                StatusCode::UNAUTHORIZED,
                Json(json!({ "error": "webhook-token-mismatch" })),
            );
        }
    }

    let Some(inbound) = normalize(&platform, bot_id, &payload) else {
        return (
            StatusCode::NOT_FOUND,
            Json(json!({
                "error": "no-inbound-route",
                "platform": platform,
                "answers_inbound": answers_inbound(&platform),
            })),
        );
    };

    if inbound.text.trim().is_empty() {
        return (
            StatusCode::BAD_REQUEST,
            Json(json!({
                "error": "empty-turn",
                "platform": platform,
                "detail": "the payload carried no text for the bot to answer",
            })),
        );
    }

    let gateway = super::gateway();
    let admitted = gateway.admit(&inbound);
    let turn_id = if inbound.platform_message_id.is_empty() {
        admitted.key.canonical()
    } else {
        inbound.platform_message_id.clone()
    };
    let guards = gateway.guards();
    if !guards.claim_answer(&admitted.key, &turn_id) {
        return (
            StatusCode::CONFLICT,
            Json(json!({
                "error": "duplicate-turn",
                "session_id": admitted.session_id,
                "turn_id": turn_id,
            })),
        );
    }

    let typing = guards.begin_typing(&admitted.key, &turn_id);
    let answer = answer_turn(&state, &admitted, &inbound).await;
    guards.end_typing(&admitted.key, &turn_id);

    // An empty answer is not a message the platform can carry: sending one
    // would fail at the provider and report a delivery that never happened.
    if answer.trim().is_empty() {
        guards.release_answer(&admitted.key, &turn_id);
        return (
            StatusCode::BAD_GATEWAY,
            Json(json!({
                "error": "empty-answer",
                "platform": admitted.key.platform,
                "session_id": admitted.session_id,
                "turn_id": turn_id,
                "delivered": false,
            })),
        );
    }

    let locale = botlib::i18n::Locale::default();
    let connection = super::roster::platform(&platform)
        .map(|profile| super::routes::connect(profile, Some(bot_id), Some(&reader)))
        .unwrap_or(ConnectionState::Unknown);

    let request = DeliveryRequest {
        platform: platform.clone(),
        chat_id: inbound.key.chat_id.clone(),
        thread_id: inbound.key.thread_id.clone(),
        turn_id: turn_id.clone(),
        text: answer.clone(),
        attachments: Vec::new(),
        // A plain channel post stays a channel post: the answer is a threaded
        // reply only when the inbound message itself was in a thread.
        reply: inbound.key.has_thread().then(|| inbound.reply.clone()),
        wants_typing: true,
        wants_streaming: false,
    };
    let plan = gateway.plan(&request, connection, &locale);
    let notes = plan.notes_text();
    let drop_reasons = plan.drop_reasons();
    let outbound = plan.into_turn(admitted.key.clone());
    let route = super::adapter::route_for(&platform, bot_id, state.conn.clone());
    let delivery = route.label();

    let sent = match route {
        AdapterRoute::Gateway(adapter) => adapter.deliver(&outbound).await,
        _ => Err(format!(
            "gateway: {platform} is not sent by the gateway transport ({delivery})"
        )),
    };

    match sent {
        Ok(outcome) => (
            StatusCode::OK,
            Json(json!({
                "platform": admitted.key.platform,
                "chat_id": admitted.key.chat_id,
                "thread_id": admitted.key.thread_id,
                "session_id": admitted.session_id,
                "turn_id": turn_id,
                "answer": answer,
                "delivery": delivery,
                "delivered": outcome.delivered,
                "platform_message_id": outcome.platform_message_id,
                "typing_raised": typing,
                "drop_reasons": drop_reasons,
                "notes": notes,
            })),
        ),
        Err(error) => {
            // Nothing left, so a redelivery may retry the same turn instead of
            // being refused as a duplicate for a reply that never went out.
            guards.release_answer(&admitted.key, &turn_id);
            botlog::safe_warn!("gateway: {platform} answer not delivered: {error}");
            (
                StatusCode::BAD_GATEWAY,
                Json(json!({
                    "platform": admitted.key.platform,
                    "session_id": admitted.session_id,
                    "turn_id": turn_id,
                    "delivery": delivery,
                    "delivered": false,
                    "error": "delivery-failed",
                    "drop_reasons": drop_reasons,
                    "notes": notes,
                })),
            )
        }
    }
}

/// Runs the bot pipeline for one admitted turn and returns its answer.
///
/// The pipeline is the same entry point the socket and the channel crates use
/// (`run_pipeline_for_channel`); the reply is accumulated here because the
/// gateway sends one answer per turn, not a stream of chunks.
async fn answer_turn(
    state: &Arc<AppState>,
    admitted: &super::AdmittedTurn,
    inbound: &InboundTurn,
) -> String {
    let message = botlib::models::UserMessage::text(
        admitted.key.bot_id.to_string(),
        inbound.key.chat_id.clone(),
        admitted.session_id.to_string(),
        &inbound.key.platform,
        &inbound.text,
    );

    let (tx, mut rx) = tokio::sync::mpsc::channel(16);
    let sink = crate::core::bot::pipeline::MpscChannelSink(tx);
    let pipeline_state = state.clone();
    let handle = tokio::spawn(async move {
        crate::core::bot::pipeline::run_pipeline_for_channel(&pipeline_state, &message, &sink).await
    });

    let mut answer = String::new();
    while let Some(chunk) = rx.recv().await {
        if !chunk.content.is_empty() {
            answer.push_str(&chunk.content);
        }
    }

    match handle.await {
        Ok(Ok(())) => {}
        Ok(Err(error)) => botlog::safe_warn!(
            "gateway: pipeline failed for session {}: {error}",
            admitted.session_id
        ),
        Err(error) => botlog::safe_warn!(
            "gateway: pipeline task failed for session {}: {error}",
            admitted.session_id
        ),
    }

    answer
}
