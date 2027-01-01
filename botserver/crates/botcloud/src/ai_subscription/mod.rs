pub mod api;
mod balance;
pub mod errors;
pub mod hosted_inference;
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
#[cfg(test)]
mod ledger_invariants_tests;

pub use errors::{AiAuthorizationError, AiQuotaError, AiSubscriptionError};
pub use types::*;

use crate::ai_subscription::errors::AiAuthorizationError as AuthError;
use crate::ai_subscription::store_common::open_conn;
use crate::ai_subscription::store_ledger::reserve_usage;
use crate::ai_subscription::store_settlement::{release_usage, settle_usage};
use crate::ai_subscription::store_subscriptions::{
    active_subscription_for_bot, load_subscription, resolve_for_use,
};
use crate::ai_subscription::store_summary::usage_visibility;
use crate::ai_subscription::types::{KeyOwnership as GuardKeyOwnership, ReserveUsageRequest};
use chrono::Utc;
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
    let secrets = manager
        .get_optional_secret_uncached(&path)
        .await
        .map_err(|_| AiSubscriptionError::Storage("vault"))?
        .unwrap_or_default();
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
    drop(conn);
    let key_ownership = detect_key_ownership_from_vault(
        provider,
        customer_org_id,
        customer_branch_id,
        true,
    )
    .await?;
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
    store_summary::authorize_customer_usage_visibility(
        subscription.customer_org_id,
        subscription.customer_branch_id,
        authorized_org_id,
        authorized_branch_id,
    )?;
    let org_id = subscription.customer_org_id;
    let branch_id = subscription.customer_branch_id;
    drop(conn);
    let key_ownership = detect_key_ownership_from_vault(provider, org_id, branch_id, true).await?;
    usage_visibility(
        pool,
        subscription_id,
        authorized_org_id,
        authorized_branch_id,
        key_ownership,
    )
}
pub const AI_INPUT_COMPONENT: &str = "input_tokens";
pub const AI_OUTPUT_COMPONENT: &str = "output_tokens";

/// A hosted inference operation reserved against an active AI subscription.
/// Kept opaque to the caller except for safe diagnostic identifiers.
#[derive(Debug, Clone)]
pub struct InferenceUsageGuard {
    pub subscription_id: Uuid,
    pub customer_org_id: Uuid,
    pub operation_id: String,
    pub reserved_input: i64,
    pub reserved_output: i64,
    pub key_ownership: GuardKeyOwnership,
    pub provider: String,
    pub model_id: String,
}

/// Reserve input and output token estimates against the bot's active AI
/// subscription before a hosted provider call. Returns `None` when the bot has
/// no active AI subscription, so the platform llm_budget gate remains in use.
pub async fn begin_inference_usage(
    pool: &DbPool,
    bot_id: Uuid,
    operation_id: &str,
    model_id: &str,
    provider: &str,
    estimated_input_units: i64,
    estimated_output_units: i64,
) -> Result<Option<InferenceUsageGuard>, AiSubscriptionError> {
    let Some(active) = active_subscription_for_bot(pool, bot_id)? else {
        return Ok(None);
    };
    let provider_trimmed = provider.trim();
    if provider_trimmed.is_empty() {
        return Err(AiSubscriptionError::Validation(
            "provider is required for subscription usage",
        ));
    }
    let resolved = resolve_billable_source_for_use(
        pool,
        active.id,
        active.customer_org_id,
        active.customer_branch_id,
        bot_id,
        model_id,
        provider_trimmed,
    )
    .await?;
    let input_units = estimated_input_units.clamp(1, crate::ai_subscription::policy::MAX_UNITS);
    let output_units = estimated_output_units.clamp(1, crate::ai_subscription::policy::MAX_UNITS);
    let now = Utc::now();
    let reserve = |component: &str, units: i64| ReserveUsageRequest {
        operation_id: operation_id.to_string(),
        metric_component: component.to_string(),
        subscription_id: active.id,
        bot_id,
        model_id: resolved.model_id.clone(),
        provider: resolved.provider.clone(),
        requested_units: units,
        source_timestamp: now,
    };
    reserve_usage(pool, &resolved, &reserve(AI_INPUT_COMPONENT, input_units))?;
    if let Err(error) = reserve_usage(pool, &resolved, &reserve(AI_OUTPUT_COMPONENT, output_units)) {
        let _ = release_usage(pool, operation_id, AI_INPUT_COMPONENT, active.customer_org_id);
        return Err(error);
    }
    Ok(Some(InferenceUsageGuard {
        subscription_id: active.id,
        customer_org_id: active.customer_org_id,
        operation_id: operation_id.to_string(),
        reserved_input: input_units,
        reserved_output: output_units,
        key_ownership: resolved.key_ownership,
        provider: resolved.provider,
        model_id: resolved.model_id,
    }))
}

/// Reconcile actual provider token usage with the reserved subscription
/// amounts. Any over-reservation is released; actual usage above the bound is
/// clamped and logged so an estimate is never billed as final.
pub fn settle_inference_usage(
    pool: &DbPool,
    guard: &InferenceUsageGuard,
    input_tokens: u64,
    output_tokens: u64,
) -> Result<(), AiSubscriptionError> {
    let reserved_input = guard.reserved_input.max(0) as u64;
    let reserved_output = guard.reserved_output.max(0) as u64;
    if input_tokens > reserved_input || output_tokens > reserved_output {
        tracing::warn!(
            "AI subscription usage exceeded reservation: input={} reserved={} output={} reserved={}",
            input_tokens,
            reserved_input,
            output_tokens,
            reserved_output
        );
    }
    let input = input_tokens.min(reserved_input) as i64;
    let output = output_tokens.min(reserved_output) as i64;
    settle_usage(
        pool,
        &guard.operation_id,
        AI_INPUT_COMPONENT,
        Some(input),
        false,
        guard.customer_org_id,
    )?;
    settle_usage(
        pool,
        &guard.operation_id,
        AI_OUTPUT_COMPONENT,
        Some(output),
        false,
        guard.customer_org_id,
    )?;
    Ok(())
}

/// Release both reserved components when the provider call failed, was
/// stopped or never produced a settled answer.
pub fn release_inference_usage(
    pool: &DbPool,
    guard: &InferenceUsageGuard,
) -> Result<(), AiSubscriptionError> {
    let mut first_error = None;
    for component in [AI_INPUT_COMPONENT, AI_OUTPUT_COMPONENT] {
        if let Err(error) =
            release_usage(pool, &guard.operation_id, component, guard.customer_org_id)
        {
            if first_error.is_none() {
                first_error = Some(error);
            }
        }
    }
    match first_error {
        Some(error) => Err(error),
        None => Ok(()),
    }
}
