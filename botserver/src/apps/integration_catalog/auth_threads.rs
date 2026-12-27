use super::auth::field;
use super::auth_steps::THREADS_STEPS;
use super::types::{AuthField, AuthMethod, AuthProfile, InputType};

const THREADS_FIELDS: &[AuthField] = &[
    field(
        "access_token",
        "Threads Access Token",
        InputType::Password,
        true,
        true,
        "Long-lived Threads token — stored in the secrets vault",
    ),
    field(
        "account_id",
        "Threads User ID",
        InputType::Text,
        false,
        false,
        "Resolved from /me on connect (optional manual target selector)",
    ),
    field(
        "username",
        "Threads Username",
        InputType::Text,
        false,
        false,
        "Used for the post permalink (resolved from /me on connect)",
    ),
];

pub(crate) static THREADS_OAUTH2: AuthProfile = AuthProfile {
    method: AuthMethod::OAuth2,
    fields: THREADS_FIELDS,
    instructions: "Connect Threads through a Meta app with the Threads API use case and the threads_basic and threads_content_publish scopes. The authorizing token is stored only in the secrets vault; the resolved Threads user id and username stay in non-secret configuration for target selection.",
    setup_steps: THREADS_STEPS,
    least_privilege: "Request only threads_basic and threads_content_publish; publish to the connected account only, refresh the long-lived token before expiry, and disconnect to delete the Vault credential.",
};
