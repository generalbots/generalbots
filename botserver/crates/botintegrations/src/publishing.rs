//! #4577 — shared publishing contract for provider-neutral destinations.
//!
//! One typed contract describes a destination's capabilities, validates a
//! publish request before enqueueing, records durable per-destination receipts
//! in an outbox, and exposes a sanitized connection model to Integrations.
//! Provider adapters stay responsible only for provider-specific validation
//! and HTTP; they never invent another posting stack or receipt shape.

mod capability;
mod connection;
mod double;
mod outbox;
mod routes;
mod store;
mod types;
mod validation;
mod worker;

pub use capability::*;
pub use connection::*;
pub use double::*;
pub use outbox::*;
pub use routes::*;
pub use store::*;
pub use types::*;
pub use validation::*;
pub use worker::*;

// #4581 — the Bluesky adapter implements `PublishAdapter` and exposes its
// transport double so destination contract tests can stay fully offline.
pub use crate::providers::bluesky::{
    request_from_action_params, AtpRequest, AtpResponse, AtpTransport, BlueskyClient,
    BlueskyCredentials, BlueskyPublishAdapter, RestAtpTransport,
};

// #4589 — the Discord adapter reuses the existing botchannels Discord sender
// and exposes its transport seam for offline destination contract tests.
pub use botchannels::discord::{
    DiscordFile, DiscordRequest, DiscordResponse, DiscordTransport, ReqwestDiscordTransport,
};
pub use crate::providers::discord::{
    auth_mode_for_envelope, credentials_from_envelope, publish_discord_request,
    DiscordCredentials, DiscordPublishAdapter,
};

#[cfg(test)]
mod tests;
