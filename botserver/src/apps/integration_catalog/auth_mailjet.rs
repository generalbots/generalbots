//! Mailjet API credential profile (#4794).
//!
//! Mailjet authenticates its v3.1 Send API and v3 REST API with HTTP Basic
//! credentials: the API Key is the username and the API Secret is the
//! password. Both values stay in the connection Vault envelope; neither is
//! written to configuration, logs or LLM context.

use super::auth::field;
use super::types::{AuthField, AuthMethod, AuthProfile, InputType};

const MAILJET_STEPS: &[&str] = &[
    "Sign in to Mailjet, open Account settings then API Key Management, and create a dedicated API key for this workspace.",
    "Copy the API Key and API Secret from the same row; Mailjet uses the key as the HTTP Basic username and the secret as the password.",
    "Paste both values here; they are stored only in the secrets vault and never in bot configuration or LLM context.",
    "In Sender domains verify the sending domain or sender address, then rotate or revoke the API key in Mailjet when access changes.",
];

const MAILJET_FIELDS: &[AuthField] = &[
    field(
        "api_key",
        "API Key",
        InputType::Password,
        true,
        true,
        "Mailjet API key from API Key Management",
    ),
    field(
        "api_secret",
        "API Secret",
        InputType::Password,
        true,
        true,
        "Stored in the secrets vault",
    ),
];

pub(crate) static MAILJET: AuthProfile = AuthProfile {
    method: AuthMethod::Basic,
    fields: MAILJET_FIELDS,
    instructions: "Use a Mailjet API Key and API Secret over HTTPS Basic authentication. Both values stay in the secrets vault and are never included in LLM context or logs.",
    setup_steps: MAILJET_STEPS,
    least_privilege: "Create a dedicated Mailjet API key and enable only the sender domain, message read and send access required by the enabled actions; revoke the key when access changes.",
};
