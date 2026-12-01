//! The gateway adapter contract (#3094).
//!
//! An adapter turns one outbound turn into the platform's own protocol. Two
//! families exist:
//!
//! * a dedicated adapter in its own crate, behind a Cargo feature, speaking a
//!   protocol that crate already owns (`telegram`, `whatsapp`, `instagram`,
//!   `msteams`, plus the built-in `web` and `voice`);
//! * [`super::http_json::HttpJsonAdapter`], the generic transport that drives
//!   any platform whose send API is one JSON POST with a chat id, a text field
//!   and an optional thread field. Its per-platform [`SendContract`] is data in
//!   [`super::contracts`] and is published with the matrix so an operator can
//!   inspect it.
//!
//! Neither family may deliver a turn the planner refused: `deliver` receives
//! the already-planned turn, so a platform that cannot take files never sees
//! the file.

use async_trait::async_trait;
use uuid::Uuid;

use super::turn::OutboundTurn;

/// What an adapter reports after delivering one turn.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct DeliveryOutcome {
    /// The platform's own id for the delivered message, so a later reply can
    /// address this turn.
    pub platform_message_id: Option<String>,
    /// Whether the adapter delivered at least one message.
    pub delivered: bool,
}

/// How the transport authenticates.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AuthStyle {
    /// `Authorization: Bearer {token}`.
    Bearer,
    /// A named header carrying the token, with a prefix the platform requires.
    Header,
    /// A query parameter carrying the token.
    Query,
}

/// One platform's send API, as data.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SendContract {
    pub method: &'static str,
    /// URL template. `{chat}`, `{token}`, `{server}` and `{txn}` are
    /// substituted; an empty field means the value is not in the URL.
    pub url: &'static str,
    pub auth: AuthStyle,
    /// Header name for [`AuthStyle::Header`].
    pub auth_header: &'static str,
    /// Prefix for the header value, e.g. `Bot ` for one platform's bot scope.
    pub auth_prefix: &'static str,
    /// Query parameter name for [`AuthStyle::Query`].
    pub auth_query: &'static str,
    /// Credential field holding the token, relative to the platform prefix.
    pub token_field: &'static str,
    /// Credential field holding a self-hosted server URL, when there is one.
    pub server_field: &'static str,
    /// Body field carrying the chat id; empty when the chat is in the URL.
    pub chat_field: &'static str,
    /// Dot path of the message text.
    pub text_field: &'static str,
    /// Dot path of the thread/reply id; empty when the platform has none.
    pub thread_field: &'static str,
    /// Literal body fields the API always requires. A `{field}` value is
    /// substituted with that platform's credential.
    pub const_fields: &'static [(&'static str, &'static str)],
    /// Static headers the API always requires. A `{field}` value is
    /// substituted with that platform's credential; it is never logged.
    pub const_headers: &'static [(&'static str, &'static str)],
    /// Request content type: JSON, or the form encoding some APIs require.
    pub content_type: &'static str,
    /// Dot path of the created message id in the response.
    pub message_id_field: &'static str,
}

/// The transport contract every gateway adapter implements.
#[async_trait]
pub trait GatewayAdapter: Send + Sync + std::fmt::Debug {
    /// The channel id this adapter serves.
    fn platform(&self) -> &str;

    /// Delivers one planned turn.
    async fn deliver(&self, turn: &OutboundTurn) -> Result<DeliveryOutcome, String>;
}

/// The adapter that carries a turn on `platform` for one bot.
///
/// Returns `None` when the platform has no delivery implementation in this
/// build: either the roster does not know it, or its adapter is a Cargo
/// feature that was not compiled in. A caller that gets `None` degrades the
/// turn instead of pretending it was sent.
pub fn adapter_for(
    platform: &str,
    bot_id: Uuid,
    pool: botcore::shared::utils::DbPool,
) -> Option<std::sync::Arc<dyn GatewayAdapter>> {
    let profile = super::roster::platform(platform)?;
    let contract = super::contracts::contract(profile.id)?;
    if !super::adapter_compiled(profile) {
        return None;
    }
    Some(std::sync::Arc::new(super::http_json::HttpJsonAdapter::new(
        profile.id, bot_id, contract, pool,
    )))
}
