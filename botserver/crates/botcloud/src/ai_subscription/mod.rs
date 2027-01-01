pub mod api;
pub mod errors;
pub mod policy;
pub mod store_common;
pub mod store_ledger;
pub mod store_offers;
pub mod store_settlement;
pub mod store_subscriptions;
pub mod store_summary;
pub mod store_topup;
pub mod types;

#[cfg(test)]
mod tests;

pub use errors::{AiAuthorizationError, AiQuotaError, AiSubscriptionError};
pub use types::*;

use crate::ai_subscription::errors::AiAuthorizationError as AuthError;
use crate::ai_subscription::store_common::open_conn;
use crate::ai_subscription::store_subscriptions::{
    load_subscription, resolve_for_use,
};
use crate::ai_subscription::store_summary::usage_visibility;
use botlib::db_pool::DbPool;
use uuid::Uuid;

/// Resolve key ownership from the existing Vault tenant secret path without
/// reading or returning any prompt, response, attachment or key material.
pub async fn detect_key_ownership_from_vault(
    provider: &str,
    organization_id: Uuid,
    branch_id: Uuid,
    provider_funded_available: bool,
) -> Result<KeyOwnership, AiSubscriptionError> {
    let provider = provider.trim();
    if provider.is_empty()
        || provider.len() > 64
        || !provider
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(AiSubscriptionError::Validation(
            "provider must be 1..=64 alphanumeric, dash or underscore characters",
        ));
    }
    let manager = botcoresecrets::manager::SecretsManager::get_clone()
        .map_err(|_| AiSubscriptionError::Storage("vault"))?;
    let path = format!("gbo/{organization_id}/{branch_id}/{}", Uuid::nil());
    let secrets = match manager.get_secret(&path).await {
        Ok(values) => values,
        Err(_) => std::collections::HashMap::new(),
    };
    let byok_key = format!("byok_{provider}");
    let has_byok = secrets
        .get(&byok_key)
        .map(|value| !value.trim().is_empty())
        .unwrap_or(false)
        || (provider == "google"
            && secrets
                .get("oauth_google_access_token")
                .map(|value| !value.trim().is_empty())
                .unwrap_or(false));
    policy::resolve_key_ownership(has_byok, provider_funded_available).map_err(|_| {
        AuthError::KeyOwnershipUnavailable {
            provider: provider.to_string(),
        }
        .into()
    })
}

/// Resolve authorized seller, customer account, subscription, bot, model and
/// key ownership before a billable model call, across replicas.
pub async fn resolve_billable_source_for_use(
    pool: &DbPool,
    subscription_id: Uuid,
    customer_org_id: Uuid,
    customer_branch_id: Uuid,
    bot_id: Uuid,
    model_id: &str,
    provider: &str,
) -> Result<ResolvedBillableSource, AiSubscriptionError> {
    let mut conn = open_conn(pool)?;
    let subscription = load_subscription(&mut conn, subscription_id)?;
    if subscription.customer_org_id != customer_org_id {
        return Err(AuthError::Forbidden.into());
    }
    if subscription.customer_branch_id != customer_branch_id {
        return Err(AuthError::BotOutsideCustomer.into());
    }
    let key_ownership = detect_key_ownership_from_vault(
        provider,
        customer_org_id,
        customer_branch_id,
        true,
    )
    .await?;
    drop(conn);
    resolve_for_use(
        pool,
        subscription_id,
        customer_org_id,
        customer_branch_id,
        bot_id,
        model_id,
        provider,
        key_ownership,
    )
}

pub async fn usage_visibility_with_vault(
    pool: &DbPool,
    subscription_id: Uuid,
    authorized_org_id: Uuid,
    authorized_branch_id: Uuid,
    provider: &str,
) -> Result<AiUsageVisibility, AiSubscriptionError> {
    let mut conn = open_conn(pool)?;
    let subscription = load_subscription(&mut conn, subscription_id)?;
    if authorized_org_id.is_nil()
        || authorized_branch_id.is_nil()
        || (subscription.customer_org_id == authorized_org_id
            && subscription.customer_branch_id != authorized_branch_id)
        || (subscription.customer_org_id != authorized_org_id
            && subscription.seller_org_id != authorized_org_id)
    {
        return Err(AuthError::Forbidden.into());
    }
    let org_id = subscription.customer_org_id;
    let branch_id = subscription.customer_branch_id;
    drop(conn);
    let key_ownership = detect_key_ownership_from_vault(provider, org_id, branch_id, true).await?;
    usage_visibility(pool, subscription_id, authorized_org_id, key_ownership)
}
