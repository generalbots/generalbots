//! Reddit OAuth publishing auth profile (#4588).
//!
//! Kept beside the other dedicated social profiles so `auth_channels.rs`
//! stays under the repository file-size limit.

use super::auth::field;
use super::auth_steps::REDDIT_STEPS;
use super::types::{AuthField, AuthMethod, AuthProfile, InputType};

const REDDIT_FIELDS: &[AuthField] = &[
    field(
        "access_token",
        "Access Token",
        InputType::Password,
        true,
        true,
        "Reddit OAuth access token — stored in the secrets vault",
    ),
    field(
        "refresh_token",
        "Refresh Token",
        InputType::Password,
        true,
        false,
        "Permanent refresh token — stored in the secrets vault",
    ),
    field(
        "client_id",
        "Client ID",
        InputType::Text,
        false,
        false,
        "Reddit app client id used for token refresh",
    ),
    field(
        "client_secret",
        "Client Secret",
        InputType::Password,
        true,
        false,
        "Reddit app client secret — stored in the secrets vault",
    ),
    field(
        "user_agent",
        "User Agent",
        InputType::Text,
        false,
        false,
        "Descriptive Reddit user agent (defaults to generalbots-reddit-publisher/1.0)",
    ),
    field(
        "subreddit",
        "Subreddit",
        InputType::Text,
        false,
        false,
        "Target subreddit such as rust (selected after OAuth)",
    ),
];

pub(crate) static REDDIT: AuthProfile = AuthProfile {
    method: AuthMethod::OAuth2,
    fields: REDDIT_FIELDS,
    instructions: "Connect Reddit through OAuth 2.0 or paste an existing OAuth token. Tokens and client secrets stay only in the secrets vault; a descriptive User-Agent is sent with every Reddit API request. Select a subreddit from the subscribed subreddits picker before publishing.",
    setup_steps: REDDIT_STEPS,
    least_privilege: "Request only identity, read, submit and mysubreddits; use a dedicated Reddit app per workspace and select only the subreddits the workspace should publish to.",
};
