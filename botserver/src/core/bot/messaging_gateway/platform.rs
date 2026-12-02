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
/// compile a channel still says so instead of advertising it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AdapterKind {
    /// Ships in the botserver binary for every build (`web`, `voice`).
    BuiltIn,
    /// Adapter lives in its own crate behind a Cargo feature; the feature name
    /// is published so an operator knows what to enable.
    Feature(&'static str),
    /// Adapter is the gateway's own generic JSON/HTTP transport.
    Generic,
    /// Documented in the roster without a delivery implementation yet.
    None,
}

impl AdapterKind {
    /// Whether the gateway can deliver to the platform in this build.
    pub const fn is_deliverable(self) -> bool {
        match self {
            Self::BuiltIn | Self::Feature { .. } | Self::Generic => true,
            Self::None => false,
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

    /// Vault field name of one credential: `{platform}-{field}`.
    pub fn credential_field(&self, field: &str) -> String {
        format!("{}-{field}", self.id)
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
    pub connection: ConnectionState,
    pub capabilities: Vec<CapabilityEntry>,
    pub limits: DeliveryLimits,
    pub credential_fields: Vec<String>,
}
