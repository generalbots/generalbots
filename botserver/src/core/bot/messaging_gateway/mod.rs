//! Broad messaging gateway (#3094, #3103).
//!
//! One botserver process hosts every channel the gateway documents: 19
//! messaging platforms with a delivery path in a default build, behind a single
//! registry, a single per-chat session store and a single delivery planner; the
//! platforms this build does not deliver are published as pending instead of
//! being counted. A channel adapter arrives, normalises what the platform sent
//! into a turn, the gateway binds the turn to its chat and the pipeline
//! answers; on the way out the planner applies the platform's capability matrix
//! and ceilings and records a localized note for whatever it refuses to send.
//!
//! Each row names the component that actually sends the answer
//! ([`platform::DeliveryPath`]): the socket for the web chat, a channel crate
//! for the four webhook families, the gateway's own JSON transport for the
//! rest. The published matrix carries that per row, so "documented" and "the
//! gateway sends it" are never confused.
//!
//! A row also states whether an inbound turn reaches the bot at all
//! ([`platform::PlatformProfile::answers_inbound`]): the socket and the channel
//! crates answer in their own component, and one gateway-http row
//! (`mattermost`) is answered here by [`webhook`], which normalises the
//! platform payload (via [`inbound`]), runs the same pipeline and sends the
//! reply through the row's own send contract.
//!
//! The pieces:
//!
//! | module | responsibility |
//! |---|---|
//! | [`roster`] | the documented platform set, its pending rows and its lookup |
//! | [`capabilities`], [`matrices`], [`limits`] | the capability vocabulary and the documented facts |
//! | [`session`] | per-chat identity: one session and one sender per chat |
//! | [`turn`] | the inbound and outbound shapes adapters speak |
//! | [`delivery`] | what a turn may send, and what degrades |
//! | [`degradation`] | the localized note a sender reads |
//! | [`credentials`] | Vault-only channel credentials |
//! | [`adapter`], [`contracts`] | the delivery route, the transport contract and the generic JSON transport |
//! | [`inbound`] | the payload normalisers and the inbound authenticity gate |
//! | [`webhook`] | the anonymous inbound route that answers a turn |
//! | [`publish`] | the published capability matrix |
//! | [`routes`] | the HTTP surface that publishes it |
//!
//! Credentials are never in this module: they are read from Vault per bot at
//! delivery time, and no log line or published row carries a value.

use std::sync::OnceLock;

use botlib::i18n::Locale;

pub mod adapter;
pub mod capabilities;
pub mod contracts;
pub mod credentials;
pub mod degradation;
pub mod delivery;
pub mod guards;
pub mod http_json;
pub mod inbound;
pub mod limits;
pub mod matrices;
pub mod planning;
pub mod platform;
pub mod publish;
pub mod roster;
pub mod routes;
pub mod session;
pub mod turn;
pub mod webhook;

pub use delivery::DeliveryRequest;
pub use guards::TurnGuards;

/// How many chats the session table holds before it evicts the least recently
/// active one. Both identifiers are pure functions of the key, so an evicted
/// chat resolves to exactly the same conversation when it returns.
const MAX_TRACKED_CHATS: usize = 20_000;

/// One chat admitted into the gateway.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AdmittedTurn {
    pub key: session::ChatSessionKey,
    pub session_id: uuid::Uuid,
    pub user_id: uuid::Uuid,
    pub turn_count: u64,
}

/// The gateway itself: the session table and the per-turn guards.
#[derive(Debug)]
pub struct Gateway {
    sessions: session::ChatSessionStore,
    guards: TurnGuards,
}

impl Gateway {
    /// A gateway with an empty session table.
    pub fn new() -> Self {
        Self {
            sessions: session::ChatSessionStore::new(MAX_TRACKED_CHATS),
            guards: TurnGuards::new(),
        }
    }

    /// Binds an inbound turn to its chat and returns the conversation it
    /// belongs to. The turn is recorded, so the store reflects real activity
    /// and eviction keeps the busiest chats.
    pub fn admit(&self, inbound: &turn::InboundTurn) -> AdmittedTurn {
        let record = self.sessions.resolve(&inbound.key);
        let recorded = self.sessions.record_turn(&inbound.key).unwrap_or(record);
        botlog::safe_debug!(
            "gateway: admitted {} attachments on {} (threaded: {}) as session {} for user {}",
            inbound.attachments.len(),
            inbound.key,
            inbound.key.has_thread(),
            recorded.session_id,
            recorded.user_id
        );
        AdmittedTurn {
            key: recorded.key,
            session_id: recorded.session_id,
            user_id: recorded.user_id,
            turn_count: recorded.turn_count,
        }
    }

    /// The session table, for a caller that reports the gateway's load.
    pub fn sessions(&self) -> &session::ChatSessionStore {
        &self.sessions
    }

    /// The per-turn guards, for a caller that raises a typing indicator.
    pub fn guards(&self) -> &TurnGuards {
        &self.guards
    }

    /// Plans one answer for one platform and one connection state.
    pub fn plan(
        &self,
        request: &delivery::DeliveryRequest,
        connection: platform::ConnectionState,
        locale: &Locale,
    ) -> delivery::DeliveryPlan {
        match roster::platform(&request.platform) {
            Some(profile) => delivery::plan_delivery(profile, connection, request, locale),
            None => delivery::plan_delivery(
                &roster::UNKNOWN_PLATFORM,
                platform::ConnectionState::Unknown,
                request,
                locale,
            ),
        }
    }
}

impl Default for Gateway {
    fn default() -> Self {
        Self::new()
    }
}

/// The process-wide gateway: one per botserver, every channel behind it.
pub fn gateway() -> &'static Gateway {
    static GATEWAY: OnceLock<Gateway> = OnceLock::new();
    GATEWAY.get_or_init(Gateway::new)
}

/// Whether the platform has a delivery path compiled into this build.
///
/// The answer is read from the row's [`DeliveryPath`](platform::DeliveryPath),
/// not from a second table: a `channel-crate:<name>` row resolves through the
/// Cargo feature its adapter lives behind with `cfg!`, and everything else is
/// decided by the adapter kind alone. A lean build therefore never reports a
/// channel it did not compile, and a build-scoped matrix can never publish
/// `ready` for a row the planner would refuse with `adapter-unavailable`.
pub fn adapter_compiled(profile: &platform::PlatformProfile) -> bool {
    match profile.delivery_path() {
        platform::DeliveryPath::Socket | platform::DeliveryPath::GatewayHttp => true,
        platform::DeliveryPath::ChannelCrate(_) => channel_crate_compiled(profile.id),
        platform::DeliveryPath::None => false,
    }
}

/// Whether the Cargo feature behind a channel crate was compiled in.
fn channel_crate_compiled(platform: &str) -> bool {
    match platform {
        "telegram" => cfg!(feature = "telegram"),
        "whatsapp" => cfg!(feature = "whatsapp"),
        "instagram" => cfg!(feature = "instagram"),
        "msteams" => cfg!(feature = "msteams"),
        _ => false,
    }
}

/// The connection state of one platform for one bot, from the compiled adapter
/// and the credentials Vault holds.
pub fn connection_state(
    profile: &'static platform::PlatformProfile,
    bot_id: uuid::Uuid,
    credentials: &credentials::ChannelCredentialReader,
) -> platform::ConnectionState {
    if !adapter_compiled(profile) {
        return platform::ConnectionState::AdapterUnavailable;
    }

    let missing = credentials.missing_fields(&bot_id, profile.credential_fields);
    if missing.is_empty() {
        platform::ConnectionState::Ready
    } else {
        platform::ConnectionState::MissingCredentials
    }
}
