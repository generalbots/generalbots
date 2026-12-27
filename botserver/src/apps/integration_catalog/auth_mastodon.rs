//! Mastodon instance connection profile (#4587).
//!
//! Mastodon hosts are per-instance: the operator supplies the public HTTPS
//! instance origin and an access token created on that instance. The token is
//! stored only in the connection Vault entry, never in configuration or LLM
//! context.

use super::auth::field;
use super::auth_steps::MASTODON_STEPS;
use super::types::{AuthField, AuthMethod, AuthProfile, InputType};

const MASTODON_FIELDS: &[AuthField] = &[
    field(
        "base_url",
        "Instance Base URL",
        InputType::Text,
        false,
        true,
        "https://mastodon.social",
    ),
    field(
        "access_token",
        "Access Token",
        InputType::Password,
        true,
        true,
        "Stored in the secrets vault",
    ),
];

pub(crate) static MASTODON: AuthProfile = AuthProfile {
    method: AuthMethod::Token,
    fields: MASTODON_FIELDS,
    instructions: "Connect one public HTTPS Mastodon instance with an access token that has read:accounts, read:statuses, write:media and write:statuses. The token stays in the secrets vault and is pinned to the instance origin; local, private and non-HTTPS hosts are rejected.",
    setup_steps: MASTODON_STEPS,
    least_privilege: "Create a dedicated Mastodon application on the instance with only read:accounts, read:statuses, write:media and write:statuses, and revoke or rotate the token when access changes.",
};
