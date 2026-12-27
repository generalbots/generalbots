//! Threads organic publishing destination (#4579).
//!
//! Connection setup uses the Meta/Threads OAuth entry (or a Vault-backed
//! access token), resolves the Threads user id and username, and refreshes the
//! long-lived token. Publishing reuses the existing `botchannels::threads`
//! container create/status-poll/publish request logic behind the shared #4577
//! contract.

pub mod connection;
pub mod limits;
pub mod publish;

#[cfg(test)]
mod tests;

pub use connection::{
    credentials_from_envelope, merge_rotation, normalize_request_secrets,
    provider_with_transport, refresh_long_lived_token, verify_connection,
    verify_with_provider, ThreadsCredentials,
};
pub use limits::{
    IMAGE_MIME_TYPES, MAX_IMAGE_BYTES, MAX_TEXT_CHARS, MAX_VIDEO_BYTES,
    MAX_VIDEO_DURATION_SECS, VIDEO_MIME_TYPES,
};
pub use publish::{publish_threads_request, ThreadsPublishAdapter};

pub use botchannels::threads::{
    permalink_for, ReqwestThreadsTransport, ThreadsProvider, ThreadsRequest, ThreadsResponse,
    ThreadsTransport, ThreadsUser,
};
