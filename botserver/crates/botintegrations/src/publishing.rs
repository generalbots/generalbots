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

// #4587 — the Mastodon adapter implements `PublishAdapter` and exposes its
// transport double so destination contract tests can stay fully offline.
pub use crate::providers::mastodon::{
    MastodonAccount, MastodonClient, MastodonCredentials, MastodonPublishAdapter, MastodonRequest,
    MastodonResponse, MastodonTransport, RestMastodonTransport,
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

// #4579 — the Threads adapter reuses the existing botchannels Threads
// container flow and exposes its transport seam for offline contract tests.
pub use botchannels::threads::{
    ReqwestThreadsTransport, ThreadsProvider, ThreadsRequest, ThreadsResponse,
    ThreadsTransport,
};
pub use crate::providers::threads::{
    credentials_from_envelope as threads_credentials_from_envelope, publish_threads_request,
    ThreadsCredentials, ThreadsPublishAdapter,
};

// #4578 — LinkedIn Organic member/page text, image and video publishing.
pub use crate::providers::linkedin_organic::{
    publish_linkedin_request, LinkedInAuthor, LinkedInClient, LinkedInOrganicCredentials,
    LinkedInOrganicPublishAdapter, LinkedInRequest, LinkedInResponse, LinkedInTransport,
    RestLinkedInTransport, LINKEDIN_VERSION, PROVIDER_SLUG,
};

// #4583 — Google Business Profile local post adapter and transport seam for
// offline destination contract tests.
pub use crate::providers::google_business_profile::{
    build_local_post_payload, GoogleBusinessProfileClient, GoogleBusinessProfileCredentials,
    GoogleBusinessProfilePublishAdapter, GbpAccount, GbpHttpRequest, GbpHttpResponse,
    GbpLocalPost, GbpLocation, GbpTransport, RestGbpTransport,
};

// #4588 — Reddit OAuth destination adapter, credentials and transport seam.
pub use crate::providers::reddit::{
    publish_reddit_detailed, publish_reddit_request, RedditClient, RedditCredentials,
    RedditMediaAsset, RedditOAuthTokens, RedditPublishAdapter, RedditPublishOutcome,
    RedditSubreddit, RedditSubredditAbout, RedditSubmitResult,
};
pub use botchannels::reddit::{
    RedditRequest, RedditResponse, RedditTransport, RedditUploadFile, ReqwestRedditTransport,
};

// #4582 — the Telegram adapter reuses the existing botchannels Bot API sender
// and exposes its transport seam for offline destination contract tests.
pub use botchannels::telegram::{
    ReqwestTelegramTransport, TelegramFile, TelegramRequest, TelegramResponse, TelegramTransport,
};
pub use crate::providers::telegram::{
    publish_telegram_request, TelegramCredentials, TelegramPublishAdapter,
};
pub use crate::providers::telegram::connection::credentials_from_envelope as telegram_credentials_from_envelope;

#[cfg(test)]
mod tests;
