//! Inbound turns for the gateway's own webhook route (#3094).
//!
//! A platform that posts its messages to the gateway (an outgoing webhook)
//! arrives in the platform's own JSON shape. This module is the only place that
//! knows those shapes: it normalises a payload into the gateway's
//! [`InboundTurn`] and decides whether a delivery is authentic, and then
//! [`super::webhook`] runs the bot pipeline the socket and the channel crates
//! run, plans the answer against the platform's capabilities and hands it to
//! the transport that sends it.
//!
//! One row answers inbound turns in this build — Mattermost — because the
//! gateway documents that channel as reachable end to end only where an
//! inbound route exists (`PlatformProfile::answers_inbound`). A platform
//! without a normaliser is refused instead of being quietly admitted with a
//! guessed chat id.

use serde::Deserialize;
use serde_json::Value;
use uuid::Uuid;

use super::session::ChatSessionKey;
use super::turn::{InboundTurn, ReplyTarget};

/// The channel id of the platform that answers inbound turns in this build.
pub const MATTERMOST: &str = "mattermost";

/// Vault key of the Mattermost outgoing-webhook token.
///
/// The webhook route is anonymous — the platform posts from its own
/// infrastructure and holds no session — so this token is the only proof a
/// delivery is genuine. It is mandatory: an unconfigured token refuses every
/// delivery instead of accepting one (the same fail-closed rule the Telegram
/// gate applies).
pub const WEBHOOK_TOKEN_FIELD: &str = "mattermost-verify-token";

/// What the inbound authenticity gate decided.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryAuth {
    /// The delivered token matches the configured secret.
    Verified,
    /// The token is absent or does not match the configured secret.
    Mismatch,
    /// No token is configured, so no delivery can be proven authentic.
    Unconfigured,
}

/// Decides whether a delivery is authentic, comparing in constant time so the
/// secret cannot be recovered byte by byte from response timing.
pub(super) fn authorize_delivery(expected: &str, provided: Option<&str>) -> DeliveryAuth {
    let expected = expected.trim();
    if expected.is_empty() {
        return DeliveryAuth::Unconfigured;
    }
    // Only horizontal whitespace is padding: a pasted token may carry spaces,
    // any other control character means the value is not the secret.
    let provided = provided.unwrap_or("").trim_matches([' ', '\t']);
    if provided.is_empty() {
        return DeliveryAuth::Mismatch;
    }
    if botsecurity_core::constant_time::eq_str(expected, provided) {
        DeliveryAuth::Verified
    } else {
        DeliveryAuth::Mismatch
    }
}

/// A Mattermost outgoing webhook payload.
///
/// Only the fields the gateway reads are modelled; Mattermost sends more
/// (`team_id`, `channel_name`, `trigger_word`, `file_ids`) and a channel that
/// needs them can extend this struct without changing the route.
#[derive(Debug, Deserialize)]
struct MattermostWebhook {
    #[serde(default)]
    text: String,
    #[serde(default)]
    channel_id: String,
    #[serde(default)]
    user_name: String,
    #[serde(default)]
    post_id: String,
    #[serde(default)]
    root_id: String,
}

/// Normalises a platform payload into the gateway's turn shape.
///
/// `None` means this build has no inbound route for that platform; the caller
/// answers with the roster's own status rather than inventing a chat.
pub fn normalize(platform: &str, bot_id: Uuid, payload: &Value) -> Option<InboundTurn> {
    match super::roster::normalize_platform_id(platform).as_str() {
        MATTERMOST => mattermost(bot_id, payload),
        _ => None,
    }
}

/// Whether this build runs the bot pipeline for inbound turns on `platform`.
pub fn answers_inbound(platform: &str) -> bool {
    super::roster::platform(platform).is_some_and(|profile| profile.answers_inbound)
}

/// Mattermost: the channel is the conversation, `root_id` is the thread and
/// `post_id` is the turn a later answer replies to.
fn mattermost(bot_id: Uuid, payload: &Value) -> Option<InboundTurn> {
    let webhook: MattermostWebhook = serde_json::from_value(payload.clone()).ok()?;
    let chat_id = webhook.channel_id.trim();
    if chat_id.is_empty() {
        botlog::safe_warn!(
            "gateway: mattermost payload from user '{}' has no channel_id; refusing the turn",
            webhook.user_name.trim()
        );
        return None;
    }

    let thread = webhook.root_id.trim();
    let key = ChatSessionKey::in_thread(bot_id, MATTERMOST, chat_id, thread);
    let reply = ReplyTarget {
        platform_thread_id: key.thread_id.clone(),
        turn_id: Some(webhook.post_id.trim().to_string()).filter(|id| !id.is_empty()),
    };

    Some(InboundTurn {
        key,
        text: webhook.text,
        attachments: Vec::new(),
        reply,
        platform_message_id: webhook.post_id.trim().to_string(),
    })
}

/// Marks this module's platform list as published data: a new inbound route is
/// one normaliser above plus the row's `answers_inbound` flag, never a change
/// in the transport.
pub fn supported_platforms() -> Vec<&'static str> {
    super::roster::deliverable_platforms()
        .filter(|profile| profile.answers_inbound)
        .map(|profile| profile.id)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::{
        answers_inbound, authorize_delivery, normalize, supported_platforms, DeliveryAuth,
        MATTERMOST,
    };
    use serde_json::json;
    use uuid::Uuid;

    fn payload() -> serde_json::Value {
        json!({
            "text": "hello bot",
            "channel_id": "chan-1",
            "user_id": "user-1",
            "user_name": "ana",
            "post_id": "post-9",
            "root_id": "",
            "team_id": "team-1",
            "channel_name": "town-square",
            "trigger_word": ""
        })
    }

    #[test]
    fn a_mattermost_webhook_becomes_a_chat_turn() {
        let bot = Uuid::new_v4();
        let turn = normalize(MATTERMOST, bot, &payload()).expect("a mattermost turn");
        assert_eq!(turn.key.bot_id, bot);
        assert_eq!(turn.key.platform, MATTERMOST);
        assert_eq!(turn.key.chat_id, "chan-1");
        assert!(!turn.key.has_thread());
        assert_eq!(turn.text, "hello bot");
        assert_eq!(turn.platform_message_id, "post-9");
        assert_eq!(
            turn.reply.turn_id.as_deref(),
            Some("post-9"),
            "the answer addresses the post it answers"
        );
    }

    #[test]
    fn a_reply_inside_a_thread_lands_in_that_thread() {
        let mut threaded = payload();
        threaded["root_id"] = json!("root-7");
        let turn = normalize(MATTERMOST, Uuid::new_v4(), &threaded).expect("a threaded turn");
        assert!(turn.key.has_thread());
        assert_eq!(turn.key.thread_id.as_deref(), Some("root-7"));
        assert_eq!(
            turn.reply.platform_thread_id.as_deref(),
            Some("root-7"),
            "the reply carries the thread the platform addresses"
        );
    }

    /// Two chats of the same bot are two conversations, which is AC1 for the
    /// gateway's own inbound route.
    #[test]
    fn two_channels_of_one_bot_resolve_to_independent_sessions() {
        let bot = Uuid::new_v4();
        let first = normalize(MATTERMOST, bot, &payload()).expect("first");
        let mut other = payload();
        other["channel_id"] = json!("chan-2");
        let second = normalize(MATTERMOST, bot, &other).expect("second");
        assert_ne!(first.key.session_id(), second.key.session_id());
    }

    #[test]
    fn a_payload_without_a_channel_is_refused() {
        let mut broken = payload();
        broken["channel_id"] = json!("  ");
        assert!(normalize(MATTERMOST, Uuid::new_v4(), &broken).is_none());
    }

    /// A platform the build does not answer inbound on is refused instead of
    /// being admitted with a guessed chat.
    #[test]
    fn a_platform_without_an_inbound_route_has_no_normaliser() {
        assert!(normalize("slack", Uuid::new_v4(), &payload()).is_none());
        assert!(normalize("carrier-pigeon", Uuid::new_v4(), &payload()).is_none());
    }

    /// The published flag and the normaliser agree: the row that advertises an
    /// inbound route is the row this module can parse.
    #[test]
    fn only_the_answered_rows_accept_inbound() {
        assert!(answers_inbound(MATTERMOST));
        assert!(!answers_inbound("slack"));
        assert_eq!(supported_platforms(), vec![MATTERMOST]);
        for platform in supported_platforms() {
            assert!(normalize(platform, Uuid::new_v4(), &payload()).is_some());
        }
    }

    /// The anonymous webhook route fails closed: no configured token refuses
    /// the delivery, a wrong token is a mismatch, and only an exact match is
    /// accepted.
    #[test]
    fn the_webhook_token_gate_fails_closed() {
        assert_eq!(
            authorize_delivery("", Some("anything")),
            DeliveryAuth::Unconfigured
        );
        assert_eq!(authorize_delivery("  ", None), DeliveryAuth::Unconfigured);
        assert_eq!(
            authorize_delivery("secret-token", None),
            DeliveryAuth::Mismatch
        );
        assert_eq!(
            authorize_delivery("secret-token", Some("")),
            DeliveryAuth::Mismatch
        );
        assert_eq!(
            authorize_delivery("secret-token", Some("secret-tokens")),
            DeliveryAuth::Mismatch
        );
        assert_eq!(
            authorize_delivery("secret-token", Some(" secret-token ")),
            DeliveryAuth::Verified
        );
        assert_eq!(
            authorize_delivery("secret-token", Some("secret-token\n")),
            DeliveryAuth::Mismatch,
            "a newline is not padding"
        );
    }

    /// The anonymity of the webhook route is only acceptable because the row
    /// declares the token the gate reads: an operator reading the matrix sees
    /// every key they must write.
    #[test]
    fn the_answered_row_declares_the_webhook_token() {
        let profile = super::super::roster::platform(MATTERMOST).expect("mattermost");
        assert!(profile
            .credential_fields
            .contains(&super::WEBHOOK_TOKEN_FIELD));
    }
}
