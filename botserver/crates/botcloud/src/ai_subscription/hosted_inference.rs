//! Adapter between the chat inference pipeline and the AI subscription
//! usage ledger (#4240).
//!
//! Hosted inference reserves credit before the provider request, settles the
//! provider-reported usage (or holds an unknown count for review), and
//! releases the hold when the request fails or is stopped. The pipeline calls
//! this boundary only when the bot has an active provider-sold subscription;
//! otherwise it keeps the existing platform `llm_budget` ledger (#4647).
//!
//! BYOK calls record zero hosted-credit usage and keep the provider key
//! ownership separate. Unlimited allowances reserve against the hard cap when
//! present. Zero and unknown allowances never spend hosted credits silently.

use crate::ai_subscription::errors::AiSubscriptionError;
use crate::ai_subscription::store_common::open_conn;
use crate::ai_subscription::store_ledger::reserve_usage;
use crate::ai_subscription::store_settlement::{release_usage, settle_usage};
use crate::ai_subscription::store_subscriptions::resolve_for_use;
use crate::ai_subscription::types::{
    KeyOwnership, LedgerEntryView, ReserveUsageRequest, ReserveUsageResult,
};
use botlib::db_pool::DbPool;
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::Uuid as SqlUuid;
use uuid::Uuid;

/// One ledger row per inference attempt for all token components. The
/// persistent meter maps this component to the AI units meter.
pub const HOSTED_INFERENCE_METRIC: &str = "token_total";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct HostedInferenceReservation {
    pub customer_org_id: Uuid,
    pub seller_org_id: Uuid,
    pub result: ReserveUsageResult,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum HostedInferenceReserveOutcome {
    /// The bot has no active provider-sold subscription; the caller keeps the
    /// platform LLM budget behavior.
    NoSubscription,
    /// Hosted credits (or a BYOK/platform-fee record) were reserved.
    Reserved(HostedInferenceReservation),
}

#[derive(QueryableByName)]
struct ActiveSubscriptionRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    customer_org_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    customer_branch_id: Uuid,
}

fn active_subscription_for_bot(
    conn: &mut diesel::PgConnection,
    bot_id: Uuid,
) -> Result<Option<ActiveSubscriptionRow>, AiSubscriptionError> {
    if bot_id.is_nil() {
        return Ok(None);
    }
    // Scope must match the bot's exact branch and organization. A subscription
    // from another seller/tenant can never drive this bot's inference.
    Ok(diesel::sql_query(
        "SELECT s.id AS id, s.customer_org_id AS customer_org_id, \
                s.customer_branch_id AS customer_branch_id \
         FROM ai_subscriptions s \
         JOIN bots b ON b.id = s.bot_id \
         LEFT JOIN branches br ON br.id = b.branch_id \
         WHERE s.bot_id = $1 AND s.status = 'active' \
           AND s.customer_branch_id = b.branch_id \
           AND s.customer_org_id = COALESCE(br.org_id, b.org_id) \
         ORDER BY s.created_at DESC, s.id DESC \
         LIMIT 1",
    )
    .bind::<SqlUuid, _>(bot_id)
    .get_result::<ActiveSubscriptionRow>(conn)
    .optional()?)
}

/// Reserve hosted inference usage for one provider attempt. Returns
/// `NoSubscription` when the bot is not covered by a provider-sold AI
/// subscription, letting the pipeline fall back to the platform budget.
pub fn reserve_hosted_inference(
    pool: &DbPool,
    bot_id: Uuid,
    operation_id: &str,
    model_id: &str,
    provider: &str,
    requested_units: i64,
    key_ownership: KeyOwnership,
    source_timestamp: DateTime<Utc>,
) -> Result<HostedInferenceReserveOutcome, AiSubscriptionError> {
    let mut conn = open_conn(pool)?;
    let active = active_subscription_for_bot(&mut conn, bot_id)?;
    drop(conn);
    let Some(active) = active else {
        return Ok(HostedInferenceReserveOutcome::NoSubscription);
    };
    let resolved = resolve_for_use(
        pool,
        active.id,
        active.customer_org_id,
        active.customer_branch_id,
        bot_id,
        model_id,
        provider,
        key_ownership,
    )?;
    let request = ReserveUsageRequest {
        operation_id: operation_id.to_string(),
        metric_component: HOSTED_INFERENCE_METRIC.to_string(),
        subscription_id: active.id,
        bot_id,
        model_id: resolved.model_id.clone(),
        provider: resolved.provider.clone(),
        requested_units,
        source_timestamp,
    };
    let result = reserve_usage(pool, &resolved, &request)?;
    Ok(HostedInferenceReserveOutcome::Reserved(
        HostedInferenceReservation {
            customer_org_id: resolved.subscription.customer_org_id,
            seller_org_id: resolved.seller_org_id,
            result,
        },
    ))
}

/// Settle a completed inference attempt. `accepted_units = None` keeps the
/// hold in `pending_review` instead of charging an estimate. Actual usage
/// above the reserved units is bounded to the reservation so a completed turn
/// cannot leave the bucket permanently held.
pub fn settle_hosted_inference(
    pool: &DbPool,
    operation_id: &str,
    accepted_units: Option<i64>,
    reserved_units: i64,
    authorized_org_id: Uuid,
) -> Result<LedgerEntryView, AiSubscriptionError> {
    let reserved_units = reserved_units.max(0);
    let bounded = match accepted_units {
        Some(actual) if actual < 0 => {
            return Err(AiSubscriptionError::Validation(
                "accepted units must be non-negative",
            ));
        }
        Some(actual) if actual > reserved_units => {
            tracing::warn!(
                operation_id = operation_id,
                actual = actual,
                reserved_units = reserved_units,
                "Hosted inference usage settled at the reserved bound"
            );
            Some(reserved_units)
        }
        other => other,
    };
    settle_usage(
        pool,
        operation_id,
        HOSTED_INFERENCE_METRIC,
        bounded,
        false,
        authorized_org_id,
    )
}

/// Release an attempt that failed, was stopped or produced no answer. The
/// released ledger row has no accepted units and zero charge.
pub fn release_hosted_inference(
    pool: &DbPool,
    operation_id: &str,
    authorized_org_id: Uuid,
) -> Result<LedgerEntryView, AiSubscriptionError> {
    release_usage(
        pool,
        operation_id,
        HOSTED_INFERENCE_METRIC,
        authorized_org_id,
    )
}
