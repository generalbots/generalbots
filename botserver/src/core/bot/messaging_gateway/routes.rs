//! The HTTP surface of the messaging gateway (#3094).
//!
//! Four routes, all of them the gateway's own entry points:
//!
//! * `GET /api/channels/matrix` — the published capability matrix. With no
//!   `?bot=` it reports the build's own state, so a reader sees which channels
//!   this deployment compiled. With `?bot=` it resolves the connection from
//!   Vault for that bot — it reports whether the credentials exist, never what
//!   they are.
//! * `POST /api/channels/{platform}/inbound` — admits one turn from a channel
//!   adapter and answers with the conversation it belongs to. This is the
//!   production entry point: the per-chat session store is filled here, never
//!   from the platform's own payload.
//! * `POST /api/channels/{platform}/webhook` — the platform's own payload
//!   shape, normalised by [`super::inbound`]; the bot answers and the answer is
//!   sent through the row's delivery path in the same request.
//! * `POST /api/channels/{platform}/plan` — runs the delivery planner against
//!   an answer and reports what will be sent, what will degrade, which adapter
//!   carries it and what the typing and answer guards say. A channel setup UI
//!   uses it to preview a channel before the bot answers on it.

use axum::extract::{Path, Query, State};
use axum::routing::{get, post};
use axum::{Json, Router};
use botcore::shared::state::AppState;
use serde::Deserialize;
use std::sync::Arc;
use uuid::Uuid;

use super::adapter;
use super::credentials;
use super::platform::{ConnectionState, PlatformProfile};
use super::publish;
use super::roster;
use super::session::ChatSessionKey;
use super::turn::InboundTurn;

pub fn router() -> Router<Arc<AppState>> {
    Router::new()
        .route("/api/channels/matrix", get(matrix))
        .route("/api/channels/matrix/{platform}", get(platform_matrix))
        .route("/api/channels/{platform}/inbound", post(inbound))
        .route("/api/channels/{platform}/plan", post(plan))
        .route(
            "/api/channels/{platform}/webhook",
            post(super::webhook::webhook),
        )
}

/// Optional scope of the published matrix.
#[derive(Debug, Deserialize)]
pub(super) struct MatrixQuery {
    /// Bot id to resolve the connection for. Without it the route reports the
    /// build's own state.
    pub(super) bot: Option<String>,
}

/// The published matrix for every documented platform.
async fn matrix(
    State(state): State<Arc<AppState>>,
    Query(query): Query<MatrixQuery>,
) -> Json<serde_json::Value> {
    let locale = botlib::i18n::Locale::default();
    let reader = credentials::ChannelCredentialReader::new(state.conn.clone());
    let bot_id = bot_from(&query.bot);
    let resolve = |profile: &'static PlatformProfile| -> ConnectionState {
        connect(profile, bot_id, Some(&reader))
    };
    Json(publish::matrix(&resolve, &locale))
}

/// The published row for one platform.
async fn platform_matrix(
    State(state): State<Arc<AppState>>,
    Path(platform): Path<String>,
    Query(query): Query<MatrixQuery>,
) -> Json<serde_json::Value> {
    let locale = botlib::i18n::Locale::default();
    let reader = credentials::ChannelCredentialReader::new(state.conn.clone());
    let bot_id = bot_from(&query.bot);
    let resolve = |profile: &'static PlatformProfile| -> ConnectionState {
        connect(profile, bot_id, Some(&reader))
    };

    match publish::platform_row(&platform, &resolve, &locale) {
        Some(row) => Json(row),
        None => Json(unknown_platform(&platform)),
    }
}

/// Admits one turn from a channel and answers with its conversation.
async fn inbound(Json(turn): Json<InboundTurn>) -> Json<serde_json::Value> {
    let admitted = super::gateway().admit(&turn);
    Json(serde_json::json!({
        "platform": admitted.key.platform,
        "chat_id": admitted.key.chat_id,
        "session_id": admitted.session_id,
        "user_id": admitted.user_id,
        "turn_count": admitted.turn_count,
        "chats_tracked": super::gateway().sessions().len(),
    }))
}

/// What the delivery planner would do for one turn on one platform.
async fn plan(
    State(state): State<Arc<AppState>>,
    Path(platform): Path<String>,
    Query(query): Query<MatrixQuery>,
    Json(request): Json<super::DeliveryRequest>,
) -> Json<serde_json::Value> {
    let locale = botlib::i18n::Locale::default();
    let reader = credentials::ChannelCredentialReader::new(state.conn.clone());
    let bot_id = bot_from(&query.bot).unwrap_or_else(Uuid::nil);
    let connection = roster::platform(&platform)
        .map(|profile| connect(profile, Some(bot_id), Some(&reader)))
        .unwrap_or(ConnectionState::Unknown);

    let plan = super::gateway().plan(&request, connection, &locale);
    let key = chat_key(&platform, bot_id, &request);
    let outbound = plan.clone().into_turn(key.clone());
    let guards = super::gateway().guards();
    let typing = guards.begin_typing(&key, &request.turn_id);
    let duplicate = !guards.claim_answer(&key, &request.turn_id);
    guards.release_answer(&key, &request.turn_id);
    guards.end_typing(&key, &request.turn_id);

    let route = adapter::route_for(&platform, bot_id, state.conn.clone());

    Json(serde_json::json!({
        "plan": plan.clone(),
        "notes": plan.notes_text(),
        "drop_reasons": plan.drop_reasons(),
        "outbound": outbound,
        "session_owned": super::guards::owns_session(&key, outbound.session_id),
        "typing_raised": typing,
        "duplicate_answer_refused": duplicate,
        "delivery": route.label(),
        "chats_tracked": super::gateway().sessions().len(),
    }))
}

/// The chat the request answers.
fn chat_key(platform: &str, bot_id: Uuid, request: &super::DeliveryRequest) -> ChatSessionKey {
    match request.thread_id.as_deref() {
        Some(thread) if !thread.trim().is_empty() => {
            ChatSessionKey::in_thread(bot_id, platform, &request.chat_id, thread)
        }
        _ => ChatSessionKey::new(bot_id, platform, &request.chat_id),
    }
}

/// The connection of one platform: the bot's credentials when a bot was named,
/// otherwise whether this build compiled the adapter.
pub(super) fn connect(
    profile: &'static PlatformProfile,
    bot_id: Option<Uuid>,
    reader: Option<&credentials::ChannelCredentialReader>,
) -> ConnectionState {
    match (bot_id, reader) {
        (Some(bot_id), Some(reader)) => super::connection_state(profile, bot_id, reader),
        // A named bot whose credentials cannot be checked is not confirmed:
        // reporting it ready would publish a capability nobody verified.
        (Some(_), None) => ConnectionState::MissingCredentials,
        (None, _) => {
            if super::adapter_compiled(profile) {
                ConnectionState::Ready
            } else {
                ConnectionState::AdapterUnavailable
            }
        }
    }
}

/// The answer for a channel the roster does not know.
fn unknown_platform(platform: &str) -> serde_json::Value {
    serde_json::json!({
        "error": "unknown-channel",
        "platform": platform,
        "platforms_documented": publish::summary()["platforms_documented"],
    })
}

/// The bot a request names, or `None` when the request is build-scoped.
pub(super) fn bot_from(raw: &Option<String>) -> Option<Uuid> {
    let raw = raw.as_deref()?.trim();
    if raw.is_empty() {
        return None;
    }
    match Uuid::parse_str(raw) {
        Ok(bot_id) => Some(bot_id),
        Err(error) => {
            botlog::safe_warn!("gateway request named an unknown bot: {error}");
            None
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::platform::ConnectionState;
    use super::super::roster;
    use super::super::session::ChatSessionKey;
    use super::{bot_from, chat_key, connect, router};
    use uuid::Uuid;

    /// The three published routes must build without panicking, which is the
    /// only thing a unit test can assert about a router.
    #[test]
    fn the_router_builds_with_every_published_route() {
        let router = router();
        assert!(
            std::mem::size_of_val(&router) > 0,
            "the router was constructed"
        );
    }

    /// A request with no bot reports the build's own state, never a credential.
    #[test]
    fn a_build_scoped_request_never_reads_vault() {
        let profile = roster::platform("slack").expect("slack");
        assert_eq!(bot_from(&None), None);
        assert_eq!(
            connect(profile, None, None),
            ConnectionState::Ready,
            "a compiled adapter is reported as ready without reading a credential"
        );
    }

    #[test]
    fn an_unknown_bot_name_is_ignored_rather_than_trusted() {
        assert_eq!(bot_from(&Some("not-a-uuid".to_string())), None);
        assert_eq!(bot_from(&Some(String::new())), None);
        assert_eq!(bot_from(&Some("  ".to_string())), None);
        let bot = Uuid::new_v4();
        assert_eq!(bot_from(&Some(bot.to_string())), Some(bot));
    }

    #[test]
    fn a_platform_without_a_compiled_adapter_is_reported_as_such() {
        let profile = roster::platform("email").expect("email");
        assert_eq!(
            connect(profile, None, None),
            ConnectionState::AdapterUnavailable
        );
    }

    /// The publish path reads no credential value at all: with a bot named it
    /// resolves the connection, and the reader it needs is the caller's.
    #[test]
    fn a_bot_scoped_request_asks_the_caller_for_the_reader() {
        let profile = roster::platform("slack").expect("slack");
        let bot = Uuid::new_v4();
        assert_eq!(connect(profile, Some(bot), None).is_ready(), false);
    }

    /// AC1/AC3 — a request with a thread addresses a different conversation
    /// from the same chat without one, so a reply cannot land in the wrong
    /// turn's chat.
    #[test]
    fn a_threaded_request_addresses_its_own_conversation() {
        let bot = Uuid::new_v4();
        let chat = super::super::DeliveryRequest::text("slack", "answer");
        let threaded = super::super::DeliveryRequest {
            thread_id: Some("1710000.000100".to_string()),
            ..chat.clone()
        };
        assert_eq!(chat_key("slack", bot, &chat).has_thread(), false);
        assert_eq!(chat_key("slack", bot, &threaded).has_thread(), true);
        assert_ne!(
            chat_key("slack", bot, &chat).session_id(),
            chat_key("slack", bot, &threaded).session_id()
        );
    }

    /// A request with no thread and no chat still addresses a chat, so the
    /// guard keys stay well formed instead of panicking on an empty id.
    #[test]
    fn a_request_without_a_chat_still_builds_a_key() {
        let request = super::super::DeliveryRequest::text("slack", "answer");
        let key = chat_key("slack", Uuid::new_v4(), &request);
        assert_eq!(key.platform, "slack");
        assert_eq!(
            key.session_id(),
            ChatSessionKey::new(key.bot_id, "slack", "").session_id()
        );
    }
}
