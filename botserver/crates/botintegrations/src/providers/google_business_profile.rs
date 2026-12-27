//! Google Business Profile connector and local post destination (#4583).
//!
//! One provider backs Integrations OAuth/account/location selection, the
//! integration action plane and the shared #4577 publishing contract. Tokens
//! stay in Vault; account/location ids are non-secret configuration.

pub mod actions;
pub mod client;
pub mod connection;
pub mod limits;
pub mod publish;

#[cfg(test)]
mod tests;

pub use actions::{
    GOOGLE_BUSINESS_PROFILE_IMPLEMENTED_ACTIONS, GoogleBusinessProfileAdapter,
};
pub use client::{
    GbpAccount, GbpHttpRequest, GbpHttpResponse, GbpLocalPost, GbpLocation, GbpTransport,
    GoogleBusinessProfileClient, RestGbpTransport,
};
pub use connection::{
    credentials_from_envelope, merge_rotation, normalize_request_secrets,
    selected_configuration, verify_connection, verify_with_client,
    GoogleBusinessProfileCredentials,
};
pub use limits::{
    BUSINESS_MANAGE_SCOPE, IMAGE_MIME_TYPES, MAX_ATTACHMENTS, MAX_IMAGE_BYTES, MAX_TEXT_CHARS,
    PROVIDER_ID,
};
pub use publish::{
    build_local_post_payload, publish_google_business_profile_request,
    GoogleBusinessProfilePublishAdapter,
};
