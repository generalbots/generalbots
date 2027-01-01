//! Provider-aware worker route for queued publishing receipts (#4577/#4581/#4589/#4579).
//!
//! The HTTP enqueue route stores a queued receipt without touching Vault. This
//! authenticated route loads the matching active connection's Vault envelope,
//! builds the provider adapter, runs due receipts through the shared worker,
//! and appends the terminal per-destination receipt. Missing or invalid
//! connections fail only their own destination with an explicit error.

use std::collections::{BTreeMap, BTreeSet};
use std::sync::Arc;

use axum::extract::{Json, Path, State};
use botsecurity_auth::auth_api::types::AuthenticatedUser;
use chrono::Utc;
use serde_json::{json, Value};
use uuid::Uuid;

use crate::error::IntegrationError;
use crate::providers::discord::{DiscordCredentials, DiscordProvider};
use crate::providers::discord::publish::DiscordPublishAdapter;
use crate::providers::threads::publish::ThreadsPublishAdapter;
use crate::providers::threads::{ThreadsCredentials, ThreadsProvider};
use crate::providers::telegram::publish::TelegramPublishAdapter;
use crate::providers::telegram::{TelegramCredentials, TelegramProvider};
use crate::providers::google_business_profile::{
    GoogleBusinessProfileClient, GoogleBusinessProfileCredentials,
    GoogleBusinessProfilePublishAdapter, RestGbpTransport,
};
use crate::providers::linkedin_organic::{
    LinkedInOrganicCredentials, LinkedInOrganicPublishAdapter,
};
use crate::providers::mastodon::{
    MastodonCredentials, MastodonPublishAdapter, MastodonTransport, RestMastodonTransport,
};
use crate::providers::reddit::{
    oauth_transport as reddit_transport, RedditClient, RedditCredentials, RedditPublishAdapter,
};
use crate::publishing::{
    append_receipt, load_entries, process_due_entries,
    AtpTransport, BlueskyCredentials, BlueskyPublishAdapter,
    LinkedInTransport, PublishAdapter, PublishOutbox, PublishStatus, RestAtpTransport,
    RestLinkedInTransport,
};
use crate::repository;
use crate::request::parse_bot_id;
use crate::rows::ConnectionRow;
use crate::scope::{resolve_scope, ConnectionScope};
use crate::state::IntegrationState;

const DETERMINISTIC_DOUBLE: &str = "deterministic";
const DETERMINISTIC_FLAKY_DOUBLE: &str = "deterministic-flaky";

async fn load_provider_secret(
    state: &Arc<IntegrationState>,
    scope: &ConnectionScope,
    provider: &str,
    label: &str,
) -> Result<(ConnectionRow, Value), String> {
    let row = {
        let mut conn = state.pool.get().map_err(|_| {
            format!("connect {label} in Integrations before processing its publishing outbox")
        })?;
        repository::find_active_by_provider(&mut conn, scope, provider).map_err(|_| {
            format!("could not read the {label} publishing connection")
        })?
    };
    let row = row.ok_or_else(|| {
        format!("connect {label} in Integrations before processing its publishing outbox")
    })?;
    let envelope = state
        .vault
        .load_strict(&row.vault_path)
        .await
        .map_err(|_| format!("{label} stored credentials could not be loaded from Vault"))?;
    Ok((row, envelope))
}

async fn discord_adapter(
    state: &Arc<IntegrationState>,
    scope: &ConnectionScope,
) -> Result<Arc<dyn PublishAdapter>, String> {
    let (row, envelope) = load_provider_secret(state, scope, "discord", "Discord").await?;
    let credentials = DiscordCredentials::from_stored(&envelope, &row.configuration)
        .map_err(|_| "Discord stored webhook URL or bot token is invalid".to_string())?;
    Ok(Arc::new(DiscordPublishAdapter::with_provider(
        DiscordProvider::new(),
        credentials,
    )))
}

async fn telegram_adapter(
    state: &Arc<IntegrationState>,
    scope: &ConnectionScope,
) -> Result<Arc<dyn PublishAdapter>, String> {
    let (row, envelope) = load_provider_secret(state, scope, "telegram", "Telegram").await?;
    let credentials = TelegramCredentials::from_stored(&envelope, &row.configuration)
        .map_err(|_| "Telegram stored bot token or chat id is invalid".to_string())?;
    Ok(Arc::new(TelegramPublishAdapter::with_provider(
        TelegramProvider::new(),
        credentials,
    )))
}

async fn google_business_profile_adapter(
    state: &Arc<IntegrationState>,
    scope: &ConnectionScope,
) -> Result<Arc<dyn PublishAdapter>, String> {
    let (row, envelope) = load_provider_secret(
        state,
        scope,
        "google_business_profile",
        "Google Business Profile",
    )
    .await?;
    let credentials = GoogleBusinessProfileCredentials::from_stored(
        &envelope,
        &row.configuration,
    )
    .map_err(|_| {
        "Google Business Profile stored credentials or selected location are invalid".to_string()
    })?;
    let client = GoogleBusinessProfileClient::new(Arc::new(RestGbpTransport));
    Ok(Arc::new(GoogleBusinessProfilePublishAdapter::new(
        client,
        credentials,
    )))
}

async fn bluesky_adapter(
    state: &Arc<IntegrationState>,
    scope: &ConnectionScope,
) -> Result<Arc<dyn PublishAdapter>, String> {
    let (_row, envelope) = load_provider_secret(state, scope, "bluesky", "Bluesky").await?;
    let credentials = BlueskyCredentials::from_envelope(&envelope)
        .map_err(|_| "Bluesky stored identifier or app password is invalid".to_string())?;
    let transport: Arc<dyn AtpTransport> = Arc::new(RestAtpTransport);
    Ok(Arc::new(BlueskyPublishAdapter::new(transport, credentials)))
}

async fn threads_adapter(
    state: &Arc<IntegrationState>,
    scope: &ConnectionScope,
) -> Result<Arc<dyn PublishAdapter>, String> {
    let (row, envelope) = load_provider_secret(state, scope, "threads", "Threads").await?;
    let credentials = ThreadsCredentials::from_stored(&envelope, &row.configuration)
        .map_err(|_| "Threads stored access token is invalid".to_string())?;
    Ok(Arc::new(ThreadsPublishAdapter::with_provider(
        ThreadsProvider::new(),
        credentials,
    )))
}

async fn mastodon_adapter(
    state: &Arc<IntegrationState>,
    scope: &ConnectionScope,
) -> Result<Arc<dyn PublishAdapter>, String> {
    let (row, envelope) = load_provider_secret(state, scope, "mastodon", "Mastodon").await?;
    let credentials = MastodonCredentials::from_stored(&envelope, &row.configuration)
        .map_err(|_| "Mastodon stored instance URL or access token is invalid".to_string())?;
    let transport: Arc<dyn MastodonTransport> = Arc::new(RestMastodonTransport);
    let adapter = MastodonPublishAdapter::new(transport, credentials).map_err(|_| {
        "Mastodon stored instance URL or access token is invalid".to_string()
    })?;
    Ok(Arc::new(adapter))
}

async fn linkedin_organic_adapter(
    state: &Arc<IntegrationState>,
    scope: &ConnectionScope,
) -> Result<Arc<dyn PublishAdapter>, String> {
    let (row, envelope) =
        load_provider_secret(state, scope, "linkedin_organic", "LinkedIn Organic").await?;
    let credentials = LinkedInOrganicCredentials::from_stored(&envelope, &row.configuration)
        .map_err(|_| "LinkedIn Organic stored access token is invalid".to_string())?;
    let transport: Arc<dyn LinkedInTransport> = Arc::new(RestLinkedInTransport);
    Ok(Arc::new(LinkedInOrganicPublishAdapter::new(
        transport,
        credentials,
    )))
}

async fn reddit_adapter(
    state: &Arc<IntegrationState>,
    scope: &ConnectionScope,
) -> Result<Arc<dyn PublishAdapter>, String> {
    let (row, envelope) = load_provider_secret(state, scope, "reddit", "Reddit").await?;
    let credentials = RedditCredentials::from_stored(&envelope, &row.configuration)
        .map_err(|_| "Reddit stored OAuth token or selected subreddit is invalid".to_string())?;
    let client = RedditClient::new(reddit_transport());
    Ok(Arc::new(RedditPublishAdapter::with_client(
        client,
        credentials,
    )))
}

/// POST /api/bots/:bot_id/publishing/outbox/process
///
/// Processes every due queued receipt whose destination adapter is available:
/// Mastodon, Discord, Bluesky, Threads, LinkedIn Organic, Google Business
/// Profile, Telegram and Reddit against their Vault connections, plus the
/// deterministic offline doubles used by contract/UAT. Providers without an
/// adapter stay queued; connection failures become explicit failed receipts
/// for that destination only so sibling destinations still process.
pub async fn process_publishing_outbox(
    State(state): State<Arc<IntegrationState>>,
    user: AuthenticatedUser,
    Path(bot_id): Path<String>,
) -> Result<Json<Value>, IntegrationError> {
    let bot_uuid = parse_bot_id(&bot_id)?;
    let scope = resolve_scope(&state.pool, &user, bot_uuid)?;
    let now = Utc::now();
    let entries = {
        let mut conn = state.pool.get()?;
        load_entries(&mut conn, &scope, None)?
    };
    let mut outbox = PublishOutbox::new();
    let mut providers: BTreeSet<String> = BTreeSet::new();
    let mut doubles = Vec::new();
    for entry in entries {
        if entry.receipt.status == PublishStatus::Queued && entry.is_due(now) {
            let id = entry.id();
            let provider = entry.receipt.destination.to_string();
            outbox.hydrate(entry);
            if outbox.run_due_double(id, now)
                .map_err(|error| IntegrationError::Storage(error.to_string()))?
            {
                doubles.push(id);
            } else if provider.as_str() != DETERMINISTIC_DOUBLE
                && provider.as_str() != DETERMINISTIC_FLAKY_DOUBLE
            {
                providers.insert(provider);
            }
        }
    }
    if providers.is_empty() && doubles.is_empty() {
        return Ok(Json(json!({ "processed": [], "items": [] })));
    }
    let mut adapters: BTreeMap<String, Arc<dyn PublishAdapter>> = BTreeMap::new();
    let mut provider_errors: BTreeMap<String, String> = BTreeMap::new();
    for provider in providers {
        match provider.as_str() {
            "discord" => match discord_adapter(&state, &scope).await {
                Ok(adapter) => { adapters.insert(provider, adapter); }
                Err(message) => { provider_errors.insert(provider, message); }
            },
            "telegram" => match telegram_adapter(&state, &scope).await {
                Ok(adapter) => { adapters.insert(provider, adapter); }
                Err(message) => { provider_errors.insert(provider, message); }
            },
            "bluesky" => match bluesky_adapter(&state, &scope).await {
                Ok(adapter) => { adapters.insert(provider, adapter); }
                Err(message) => { provider_errors.insert(provider, message); }
            },
            "threads" => match threads_adapter(&state, &scope).await {
                Ok(adapter) => { adapters.insert(provider, adapter); }
                Err(message) => { provider_errors.insert(provider, message); }
            },
            "mastodon" => match mastodon_adapter(&state, &scope).await {
                Ok(adapter) => { adapters.insert(provider, adapter); }
                Err(message) => { provider_errors.insert(provider, message); }
            },
            "linkedin_organic" => match linkedin_organic_adapter(&state, &scope).await {
                Ok(adapter) => { adapters.insert(provider, adapter); }
                Err(message) => { provider_errors.insert(provider, message); }
            },
            "reddit" => match reddit_adapter(&state, &scope).await {
                Ok(adapter) => { adapters.insert(provider, adapter); }
                Err(message) => { provider_errors.insert(provider, message); }
            },
            "google_business_profile" => {
                match google_business_profile_adapter(&state, &scope).await {
                    Ok(adapter) => { adapters.insert(provider, adapter); }
                    Err(message) => { provider_errors.insert(provider, message); }
                }
            },
            _ => { /* no adapter yet: leave the receipt queued */ }
        }
    }
    let mut failed: Vec<Uuid> = Vec::new();
    if !provider_errors.is_empty() {
        for entry in outbox.due(now) {
            if let Some(message) = provider_errors.get(entry.receipt.destination.as_str()) {
                if outbox.fail(entry.receipt.id, message.clone(), now).is_ok() {
                    failed.push(entry.receipt.id);
                }
            }
        }
    }
    let mut processed = process_due_entries(&mut outbox, &adapters, now).await;
    processed.extend(failed);
    processed.extend(doubles);
    processed.sort();
    processed.dedup();
    let mut items = Vec::new();
    if !processed.is_empty() {
        let mut conn = state.pool.get()?;
        for id in &processed {
            if let Some(entry) = outbox.get(*id) {
                append_receipt(&mut conn, &scope, entry)?;
                items.push(entry.receipt.clone());
            }
        }
    }
    Ok(Json(json!({ "processed": processed, "items": items })))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::publishing::{built_in_publishing_matrix, DeterministicPublishAdapter, MediaKind, ProviderId, PublishRequest};
    use chrono::Utc;

    fn queued_request(destination: &str, key: &str) -> Result<PublishRequest, crate::publishing::PublishError> {
        Ok(PublishRequest {
            source_id: Uuid::from_u128(0x4577),
            source_kind: "campaign".to_string(),
            destination: ProviderId::parse(destination)?,
            media_kind: MediaKind::Text,
            asset_url: None,
            asset_bytes: None,
            caption: Some("fixture".to_string()),
            link: None,
            schedule_at: None,
            target_account: None,
            target_page: None,
            target_channel: None,
            metadata: BTreeMap::new(),
            idempotency_key: key.to_string(),
        })
    }

    #[test]
    fn generic_worker_runs_bluesky_and_discord_receipts_with_offline_doubles(
    ) -> Result<(), Box<dyn std::error::Error>> {
        let matrix = built_in_publishing_matrix();
        let mut adapters: BTreeMap<String, Arc<dyn PublishAdapter>> = BTreeMap::new();
        for provider in ["bluesky", "discord", "linkedin_organic"] {
            adapters.insert(
                provider.to_string(),
                Arc::new(DeterministicPublishAdapter::new(matrix.clone(), provider)),
            );
        }
        let now = Utc::now();
        let mut outbox = PublishOutbox::new();
        let bluesky = outbox.enqueue(queued_request("bluesky", "worker-bluesky")?, now)?;
        let discord = outbox.enqueue(queued_request("discord", "worker-discord")?, now)?;
        let linkedin =
            outbox.enqueue(queued_request("linkedin_organic", "worker-linkedin_organic")?, now)?;
        let runtime = tokio::runtime::Builder::new_current_thread().build()?;
        runtime.block_on(async {
            let processed = process_due_entries(&mut outbox, &adapters, now).await;
            assert_eq!(processed.len(), 3);
        });
        for id in [bluesky.receipt.id, discord.receipt.id, linkedin.receipt.id] {
            let receipt = outbox
                .get(id)
                .ok_or("receipt missing after worker pass")?
                .receipt
                .clone();
            assert_eq!(receipt.status, PublishStatus::Published);
            assert_eq!(receipt.attempts, 1);
            assert!(receipt.remote_id.is_some());
        }
        Ok(())
    }
}
