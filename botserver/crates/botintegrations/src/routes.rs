use std::sync::Arc;

use axum::routing::{get, post};
use axum::Router;

use crate::banking_handlers;
use crate::banking_handlers_events;
use crate::banking_handlers_import;
use crate::banking_pluggy_consent;
use crate::banking_pluggy_handlers;
use crate::banking_pluggy_sync;
use crate::handlers_actions;
use crate::handlers_automations;
use crate::handlers_connections;
use crate::handlers_context;
use crate::handlers_lifecycle;
use crate::handlers_mentions;
use crate::handlers_setup;
use crate::plaid_handlers;
use crate::state::IntegrationState;

/// Canonical tenant-scoped integration connection control plane (#939).
///
/// The legacy `/api/integrations/connectors` + `/api/integrations/etl` router
/// that used to live here is gone: `botsources` serves that namespace as a
/// strict superset (templates, test, sync, run, create) in every build that
/// compiles both features, and the default bundle enables both — the legacy
/// handlers were unreachable dead code (#1350).
///
/// All routes resolve the caller's tenant scope server-side from the
/// authenticated user extension; credentials never appear in responses -
/// they live exclusively in Vault.
pub fn configure_connection_routes() -> Router<Arc<IntegrationState>> {
    Router::new()
        .route(
            "/api/bots/:bot_id/integration-connections",
            get(handlers_connections::list).post(handlers_connections::create),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id",
            get(handlers_connections::get_one).delete(handlers_connections::remove),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/test",
            post(handlers_lifecycle::test_connection),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/sync",
            post(handlers_lifecycle::sync_connection),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/rotate",
            post(handlers_lifecycle::rotate),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/credentials/import",
            post(crate::handlers_credential_migration::migrate_legacy),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/credentials/rollback",
            post(crate::handlers_credential_migration::rollback),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/discord/guilds",
            get(crate::discord_handlers::list_guilds),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/discord/guilds/:guild_id/channels",
            get(crate::discord_handlers::list_channels),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/discord/channel",
            post(crate::discord_handlers::select_channel),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/telegram/chats",
            get(crate::telegram_handlers::list_chats),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/telegram/chat",
            post(crate::telegram_handlers::select_chat),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/google-business/accounts",
            get(crate::google_business_profile_handlers::list_accounts),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/google-business/accounts/:account_id/locations",
            get(crate::google_business_profile_handlers::list_locations),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/google-business/location",
            post(crate::google_business_profile_handlers::select_location),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/mastodon/account",
            get(crate::mastodon_handlers::get_account),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/reddit/subreddits",
            get(crate::reddit_handlers::list_subreddits),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/reddit/subreddit",
            post(crate::reddit_handlers::select_subreddit),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/use-for-vibe",
            post(handlers_lifecycle::use_for_vibe),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/events",
            get(handlers_lifecycle::list_events),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/setup",
            get(handlers_setup::status).post(handlers_setup::review_permissions),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/consent",
            get(banking_handlers::get).post(banking_handlers::authorize),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/renew",
            post(banking_handlers::renew),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/revoke",
            post(banking_handlers::revoke),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/plaid/eligibility",
            post(plaid_handlers::eligibility),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/plaid/link-token",
            post(plaid_handlers::link_token),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/plaid/exchange",
            post(plaid_handlers::exchange),
        )
        .route(
            "/api/integrations/plaid/webhook",
            post(plaid_handlers::webhook),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/plaid/sync",
            post(crate::plaid_feed_handlers::sync),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/plaid/disconnect",
            post(crate::plaid_disconnect::disconnect),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/wise/statements",
            post(crate::banking_wise::sync_statements),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/wise/statements/sync",
            post(crate::banking_wise::sync_statements),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/wise/capability",
            post(crate::banking_wise_capability::set_capability),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/truelayer/eligibility",
            post(crate::banking_truelayer::eligibility),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/callback",
            get(banking_handlers::callback),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/refresh",
            post(banking_handlers_import::refresh),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/runs",
            get(banking_handlers_import::runs),
        )
        .route(
            "/api/integrations/banking/events/:provider",
            post(banking_handlers_events::receive_provider_event),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/pluggy/matrix",
            get(banking_pluggy_handlers::matrix),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/pluggy/institutions",
            get(banking_pluggy_handlers::institutions),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/pluggy/accounts",
            get(banking_pluggy_handlers::accounts),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/pluggy/pending",
            post(banking_pluggy_handlers::pending),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/pluggy/activate",
            post(banking_pluggy_consent::activate),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/pluggy/refresh",
            post(banking_pluggy_consent::refresh),
        )
        .route(
            "/api/bots/:bot_id/integration-connections/:connection_id/banking/pluggy/sync",
            post(banking_pluggy_sync::sync),
        )
        .route(
            "/api/bots/:bot_id/integration-actions/invoke",
            post(handlers_actions::invoke_action),
        )
        .route(
            "/api/bots/:bot_id/integrations/oauth/:provider/start",
            get(crate::oauth::start),
        )
        .route(
            "/api/bots/:bot_id/integrations/oauth/:provider/callback",
            get(crate::oauth::callback),
        )
        .route(
            "/api/integrations/oauth/:provider/callback",
            get(crate::oauth::callback_stable),
        )
        .route(
            "/api/bots/:bot_id/integrations/oauth/:provider/client",
            axum::routing::post(crate::oauth::save_client),
        )
        .route(
            "/api/bots/:bot_id/integration-automations",
            get(handlers_automations::list).post(handlers_automations::create),
        )
        .route(
            "/api/bots/:bot_id/integration-automations/:automation_id",
            axum::routing::delete(handlers_automations::remove)
                .patch(handlers_automations::toggle),
        )
        .route(
            "/api/bots/:bot_id/publishing/outbox/process",
            post(crate::publishing_worker::process_publishing_outbox),
        )
}

/// Read-only routes that never touch the secrets manager.
///
/// `context` and `mentions` answer from the database alone, so they are
/// mounted independently of the connection control plane above: that router is
/// skipped when the secrets manager cannot initialise (fail closed), and a
/// missing `/api/apps/integrations/context` made every suite app report "Status
/// unavailable" in builds without a credential store — the desktop edition has
/// no Vault at all (#2100).
pub fn configure_context_routes<S: Clone + Send + Sync + 'static>() -> Router<S> {
    Router::new()
        .route(
            "/api/apps/integrations/context",
            get(handlers_context::context),
        )
        .route(
            "/api/apps/integrations/mentions",
            get(handlers_mentions::mentions),
        )
        .route(
            "/api/apps/integrations/publishing/capabilities",
            get(crate::publishing::publishing_capabilities),
        )
        .route(
            "/api/bots/:bot_id/publishing/connections",
            get(crate::publishing::list_publishing_connections),
        )
        .route(
            "/api/bots/:bot_id/publishing/outbox",
            get(crate::publishing::get_outbox).post(crate::publishing::enqueue_publish),
        )
        .route(
            "/api/bots/:bot_id/publishing/outbox/:receipt_id/retry",
            post(crate::publishing::retry_publish),
        )
}
