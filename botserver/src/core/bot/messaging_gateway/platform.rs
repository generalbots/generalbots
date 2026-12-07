//! The platform profile: one row of the gateway roster (#3094).
//!
//! A profile is the documented description of a platform. It says how the
//! platform reaches the gateway, what it can do, where its ceilings are, which
//! adapter backs it in this build and which credentials it needs. Nothing in a
//! profile is a secret: credential *values* come from Vault at runtime
//! (`credentials`); the profile only names the fields to read.

use serde::Serialize;

use super::capabilities::{Capability, CapabilityMatrix, Support};
use super::limits::{DeliveryLimits, LIMITS_NONE};
use super::matrices::MATRIX_NONE;

/// How a platform reaches the gateway.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Transport {
    /// Browser or desktop client over the suite socket.
    Socket,
    /// The platform calls a botserver webhook.
    Webhook,
    /// The gateway polls the platform for updates.
    Polling,
    /// Mail transport: SMTP out, IMAP in.
    Mail,
    /// A public-switched-telephony voice call.
    Voice,
}

/// Which implementation delivers a turn to a platform in THIS build.
///
/// The published matrix reports this verbatim, so a build that did not
/// compile a channel still says so instead of advertising it. The component
/// that actually sends a turn is [`PlatformProfile::delivery_path`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AdapterKind {
    /// Ships in the botserver binary for every build (`web`).
    BuiltIn,
    /// Adapter lives in its own crate behind a Cargo feature; the feature name
    /// is published so an operator knows what to enable.
    Feature(&'static str),
    /// Adapter is the gateway's own generic JSON/HTTP transport.
    Generic,
    /// Documented in the roster without a delivery implementation yet.
    None,
}

/// Which component sends a turn on this platform in THIS build (#3103).
///
/// The published matrix carries this per row, because "the gateway documents
/// the platform" and "the gateway's transport sends it" are different claims.
/// An operator reading a row sees the answer path, not an adapter name.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DeliveryPath {
    /// The suite socket carries the turn: the bot's answer is written to the
    /// open WebSocket of the chat, so the platform is the browser itself.
    Socket,
    /// A channel crate owns the send path: its own webhook receives the turn
    /// and its adapter sends the answer. The gateway plans the capabilities
    /// but does not transport the turn.
    ChannelCrate(&'static str),
    /// The gateway's own generic JSON/HTTP transport sends the turn with the
    /// platform's [`SendContract`](super::adapter::SendContract).
    GatewayHttp,
    /// No delivery path exists in this build.
    None,
}

impl DeliveryPath {
    /// Whether some component can send the bot's answer to the platform.
    pub const fn is_deliverable(self) -> bool {
        !matches!(self, Self::None)
    }

    /// Whether *this path alone* runs the bot pipeline on an inbound turn.
    ///
    /// A gateway-http row is not answered by the transport itself, so a caller
    /// asking "does this channel answer the bot today?" must read
    /// [`PlatformProfile::answers_turns`], which adds the row's own inbound
    /// route. This predicate stays the narrower statement.
    pub const fn is_end_to_end(self) -> bool {
        matches!(self, Self::Socket | Self::ChannelCrate(_))
    }

    /// The stable label the published matrix carries.
    pub fn label(self) -> String {
        match self {
            Self::Socket => "socket".to_string(),
            Self::ChannelCrate(name) => format!("channel-crate:{name}"),
            Self::GatewayHttp => "gateway-http".to_string(),
            Self::None => "none".to_string(),
        }
    }
}

/// One documented platform.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct PlatformProfile {
    /// Stable id: the channel name the pipeline, the routes and Vault use.
    pub id: &'static str,
    /// English name, also the published fallback when a catalogue is absent.
    pub name: &'static str,
    /// Catalogue id of the localized name (`channels-gateway.ftl`).
    pub name_key: &'static str,
    pub transport: Transport,
    pub adapter: AdapterKind,
    /// What the platform itself can do.
    pub capabilities: CapabilityMatrix,
    /// What the platform itself accepts.
    pub limits: DeliveryLimits,
    /// Credential fields the adapter reads from Vault, never logged.
    pub credential_fields: &'static [&'static str],
    /// Whether this build's gateway runs the bot pipeline on an inbound turn
    /// and sends the answer through the row's delivery path (#3094).
    ///
    /// Only meaningful for a [`DeliveryPath::GatewayHttp`] row: the socket and
    /// the channel crates answer inbound turns in their own component, which
    /// is why they report `true` without this flag. A generic row that has a
    /// send contract but no inbound route stays `false`, so the published
    /// matrix never counts a channel the build can receive on.
    pub answers_inbound: bool,
}

impl PlatformProfile {
    /// Published name for `locale`: the catalogue entry when one ships,
    /// otherwise the English name carried by the profile.
    pub fn localized_name(&self, locale: &botlib::i18n::Locale) -> String {
        let translated = botlib::i18n::translate(locale, self.name_key, &[]);
        if translated.starts_with('[') {
            return self.name.to_string();
        }
        translated
    }

    /// Vault/config key of one credential field of a generic platform:
    /// `{platform}-{field}`. Only the gateway's own JSON transport uses this
    /// convention; a channel crate reads its own literal keys, which is why the
    /// roster declares the resolved key instead of a bare field name.
    pub fn credential_key(&self, field: &str) -> String {
        format!("{}-{field}", self.id)
    }

    /// Which component sends a turn on this platform in this build.
    ///
    /// The answer is derived from the adapter kind *and* the transport: a
    /// built-in adapter is only a delivery path on the socket. `voice` is the
    /// case that matters — the built-in voice adapter is a placeholder, there is
    /// no telephony transport in the tree, and the published matrix must not
    /// claim a call the server cannot place.
    pub const fn delivery_path(&self) -> DeliveryPath {
        match self.adapter {
            AdapterKind::BuiltIn => match self.transport {
                Transport::Socket => DeliveryPath::Socket,
                _ => DeliveryPath::None,
            },
            AdapterKind::Feature(name) => DeliveryPath::ChannelCrate(name),
            AdapterKind::Generic => DeliveryPath::GatewayHttp,
            AdapterKind::None => DeliveryPath::None,
        }
    }

    /// Whether an inbound turn on this platform reaches the bot and leaves as
    /// a sent answer in this build (#3094).
    ///
    /// The socket and the channel crates run the pipeline inside their own
    /// component; a gateway-http row only answers when its inbound route is
    /// wired, which is what [`Self::answers_inbound`] states. A generic row
    /// with a send contract alone is deliverable but not end to end.
    pub const fn answers_turns(&self) -> bool {
        match self.delivery_path() {
            DeliveryPath::Socket | DeliveryPath::ChannelCrate(_) => true,
            DeliveryPath::GatewayHttp => self.answers_inbound,
            DeliveryPath::None => false,
        }
    }
}

/// Whether the gateway can actually deliver to a platform for one bot.
///
/// This is the second input of the published matrix: the platform capability
/// intersected with the connection state is what a sender experiences.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ConnectionState {
    /// Adapter compiled in and credentials present in Vault.
    Ready,
    /// Adapter compiled in, but Vault holds no credentials for the bot.
    MissingCredentials,
    /// No adapter is compiled in this build.
    AdapterUnavailable,
    /// The platform is not in the roster.
    Unknown,
}

impl ConnectionState {
    /// Whether a turn may be delivered at all.
    pub const fn is_ready(self) -> bool {
        matches!(self, Self::Ready)
    }
}

/// The capability a platform ends up with for one bot: the platform capability
/// intersected with what the gateway can actually deliver.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize)]
pub struct EffectiveProfile {
    pub profile: &'static PlatformProfile,
    pub connection: ConnectionState,
    pub capabilities: CapabilityMatrix,
    pub limits: DeliveryLimits,
}

impl EffectiveProfile {
    /// The weaker of the platform matrix and the adapter's own reach.
    ///
    /// An adapter that is not compiled in, or a bot with no credentials, can
    /// never widen a platform capability — the published matrix is derived
    /// from this function, so it cannot outrun behaviour (#3094 AC4).
    pub fn resolve(profile: &'static PlatformProfile, connection: ConnectionState) -> Self {
        if connection.is_ready() {
            Self {
                profile,
                connection,
                capabilities: profile.capabilities,
                limits: profile.limits,
            }
        } else {
            Self {
                profile,
                connection,
                capabilities: MATRIX_NONE,
                limits: LIMITS_NONE,
            }
        }
    }

    /// Whether one capability is usable for this bot on this platform.
    pub fn supports(&self, capability: Capability) -> bool {
        self.capabilities.supports(capability)
    }

    /// Whether one capability is unavailable, so the reply degrades.
    pub fn is_missing(&self, capability: Capability) -> bool {
        self.capabilities.get(capability).is_missing()
    }
}

/// One published capability cell.
#[derive(Debug, Clone, Serialize)]
pub struct CapabilityEntry {
    pub capability: String,
    pub label_key: String,
    pub support: Support,
    pub degradation_key: String,
}

/// The published row: the platform description plus the effective result.
#[derive(Debug, Clone, Serialize)]
pub struct PlatformMatrixRow {
    pub platform: String,
    pub name: String,
    pub transport: Transport,
    pub adapter: AdapterKind,
    /// Which component sends the turn in this build: `socket`,
    /// `channel-crate:<name>`, `gateway-http` or `none`.
    pub delivery: String,
    /// `true` when that path runs the bot pipeline on an inbound turn today.
    pub end_to_end: bool,
    pub connection: ConnectionState,
    pub capabilities: Vec<CapabilityEntry>,
    pub limits: DeliveryLimits,
    pub credential_fields: Vec<String>,
}
