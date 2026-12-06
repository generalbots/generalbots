//! The gateway delivery contract (#3094, #3103).
//!
//! A turn leaves the gateway by one of three paths, and the gateway names the
//! one it uses instead of pretending every platform runs through it
//! ([`AdapterRoute`]):
//!
//! * a dedicated adapter in its own crate, behind a Cargo feature, speaking a
//!   protocol that crate already owns (`telegram`, `whatsapp`, `instagram`,
//!   `msteams`); the crate's webhook receives the turn and its adapter sends
//!   the answer, so the gateway plans the capabilities but does not transport
//!   it;
//! * the built-in `web` transport: the suite socket writes the answer to the
//!   open chat;
//! * [`super::http_json::HttpJsonAdapter`], the generic transport that drives
//!   any platform whose send API is one JSON POST with a chat id, a text field
//!   and an optional thread field. Its per-platform [`SendContract`] is data in
//!   [`super::contracts`] and is published with the matrix so an operator can
//!   inspect it.
//!
//! No path may deliver a turn the planner refused: `deliver` receives the
//! already-planned turn, so a platform that cannot take files never sees the
//! file.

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

/// Which component sends a turn on `platform` in this build (#3103).
///
/// The gateway's own transport is only one of three answers, and a caller that
/// wants to send must not mistake "the gateway has no adapter" for "the channel
/// cannot deliver". `ChannelCrate` names the crate that owns the send path, so
/// the caller reports an accurate delivery path instead of a null adapter.
#[derive(Debug, Clone)]
pub enum AdapterRoute {
    /// The gateway's generic JSON/HTTP transport, ready to deliver.
    Gateway(std::sync::Arc<dyn GatewayAdapter>),
    /// A channel crate owns the send path; the gateway plans capabilities only.
    ChannelCrate(&'static str),
    /// The suite socket carries the turn.
    Socket,
    /// No delivery path: the platform is pending or unknown, or its Cargo
    /// feature was not compiled in.
    Unavailable,
}

impl AdapterRoute {
    /// The stable label the plan route publishes.
    pub fn label(&self) -> String {
        match self {
            Self::Gateway(adapter) => format!("gateway-http:{}", adapter.platform()),
            Self::ChannelCrate(name) => format!("channel-crate:{name}"),
            Self::Socket => "socket".to_string(),
            Self::Unavailable => "unavailable".to_string(),
        }
    }
}

/// The delivery path of `platform`, as the published label, without building a
/// transport.
///
/// Pure on purpose: the plan route, the published matrix and their tests read
/// the same decision, and no database is needed to know that a platform is
/// delivered by a channel crate or by the socket.
pub fn delivery_label(platform: &str) -> String {
    let Some(profile) = super::roster::platform(platform) else {
        return "unavailable".to_string();
    };
    match profile.delivery_path() {
        super::platform::DeliveryPath::ChannelCrate(name) => {
            if super::adapter_compiled(profile) {
                format!("channel-crate:{name}")
            } else {
                "unavailable".to_string()
            }
        }
        super::platform::DeliveryPath::Socket => "socket".to_string(),
        super::platform::DeliveryPath::GatewayHttp => "gateway-http".to_string(),
        super::platform::DeliveryPath::None => "unavailable".to_string(),
    }
}

/// The adapter that carries a turn on `platform` for one bot, when the
/// gateway's own transport is the delivery path.
///
/// Returns [`AdapterRoute::Unavailable`] when the platform has no delivery path
/// in this build: the roster does not know it, its Cargo feature was not
/// compiled in, or it is published as pending. A caller that gets
/// `Unavailable` degrades the turn instead of pretending it was sent.
pub fn route_for(
    platform: &str,
    bot_id: Uuid,
    pool: botcore::shared::utils::DbPool,
) -> AdapterRoute {
    let Some(profile) = super::roster::platform(platform) else {
        return AdapterRoute::Unavailable;
    };
    match profile.delivery_path() {
        super::platform::DeliveryPath::ChannelCrate(name) => {
            if super::adapter_compiled(profile) {
                AdapterRoute::ChannelCrate(name)
            } else {
                AdapterRoute::Unavailable
            }
        }
        super::platform::DeliveryPath::Socket => AdapterRoute::Socket,
        super::platform::DeliveryPath::GatewayHttp => {
            match super::contracts::contract(profile.id) {
                Some(contract) => AdapterRoute::Gateway(std::sync::Arc::new(
                    super::http_json::HttpJsonAdapter::new(profile.id, bot_id, contract, pool),
                )),
                None => AdapterRoute::Unavailable,
            }
        }
        super::platform::DeliveryPath::None => AdapterRoute::Unavailable,
    }
}

#[cfg(test)]
mod tests {
    use super::{delivery_label, AdapterRoute};

    /// The socket is the only built-in that carries a turn end to end.
    #[test]
    fn the_socket_row_reports_the_socket() {
        assert_eq!(delivery_label("web"), "socket");
    }

    /// A channel crate owns its own send path: the gateway says so instead of
    /// reporting a missing adapter.
    #[test]
    fn a_channel_crate_row_names_its_crate() {
        assert_eq!(delivery_label("telegram"), "channel-crate:telegram");
        assert_eq!(delivery_label("msteams"), "channel-crate:msteams");
    }

    /// A generic platform is carried by the gateway's own transport; the label
    /// does not claim a channel crate for it.
    #[test]
    fn a_generic_row_reports_the_gateway_transport() {
        assert_eq!(delivery_label("slack"), "gateway-http");
    }

    /// A pending platform has no delivery path, so the answer is `unavailable`
    /// rather than a channel crate that does not exist.
    #[test]
    fn a_pending_platform_has_no_route() {
        assert_eq!(delivery_label("voice"), "unavailable");
        assert_eq!(delivery_label("email"), "unavailable");
        assert_eq!(delivery_label("carrier-pigeon"), "unavailable");
    }

    /// The label is the published vocabulary.
    #[test]
    fn a_route_label_names_the_component() {
        assert_eq!(AdapterRoute::Socket.label(), "socket");
        assert_eq!(
            AdapterRoute::ChannelCrate("msteams").label(),
            "channel-crate:msteams"
        );
        assert_eq!(AdapterRoute::Unavailable.label(), "unavailable");
    }
}
