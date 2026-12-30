use crate::ai_subscription::errors::{AiAuthorizationError, AiSubscriptionError};
use crate::ai_subscription::policy::{
    advertised_unlimited, allowance_meter, next_use_charge, parse_timezone,
};
use crate::ai_subscription::store_common::{decode_json, open_conn, IdRow, JsonRow};
use crate::ai_subscription::store_subscriptions::{load_subscription, rollover_if_needed};
use crate::ai_subscription::types::{
    AiAllowanceMode, AiNextUseCharge, AiSubscriptionStatus, AiUsageVisibility, BillableSourceType,
    KeyOwnership, ProviderUsageCurrencyTotal, ProviderUsageRow, ProviderUsageSummary,
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{Timestamptz, Uuid as SqlUuid};
use std::collections::BTreeMap;
use uuid::Uuid;


/// Return only subscription identifiers in the authenticated customer's exact organization and branch.
/// Callers must use the existing per-subscription visibility endpoint for redacted usage fields.
pub fn customer_subscription_ids(
    pool: &botlib::db_pool::DbPool,
    customer_org_id: Uuid,
    customer_branch_id: Uuid,
) -> Result<Vec<Uuid>, AiSubscriptionError> {
    if customer_org_id.is_nil() || customer_branch_id.is_nil() {
        return Err(AiAuthorizationError::Forbidden.into());
    }
    let mut conn = open_conn(pool)?;
    let rows = diesel::sql_query(
        "SELECT id FROM ai_subscriptions \
         WHERE customer_org_id = $1 AND customer_branch_id = $2 \
         ORDER BY created_at DESC, id",
    )
    .bind::<SqlUuid, _>(customer_org_id)
    .bind::<SqlUuid, _>(customer_branch_id)
    .load::<IdRow>(&mut conn)?;
    Ok(rows.into_iter().map(|row| row.id).collect())
}

/// Detailed balances and key-ownership state are customer-private. Providers
/// use `provider_usage_summary` for their seller-scoped aggregate view.
pub(crate) fn authorize_customer_usage_visibility(
    customer_org_id: Uuid,
    customer_branch_id: Uuid,
    authorized_org_id: Uuid,
    authorized_branch_id: Uuid,
) -> Result<(), AiSubscriptionError> {
    if customer_org_id.is_nil()
        || customer_branch_id.is_nil()
        || authorized_org_id.is_nil()
        || authorized_branch_id.is_nil()
        || customer_org_id != authorized_org_id
        || customer_branch_id != authorized_branch_id
    {
        return Err(AiAuthorizationError::Forbidden.into());
    }
    Ok(())
}

pub fn usage_visibility(
    pool: &botlib::db_pool::DbPool,
    subscription_id: Uuid,
    authorized_org_id: Uuid,
    authorized_branch_id: Uuid,
    key_ownership: KeyOwnership,
) -> Result<AiUsageVisibility, AiSubscriptionError> {
    let mut conn = open_conn(pool)?;
    conn.build_transaction().run::<_, AiSubscriptionError, _>(|conn| {
        diesel::sql_query(
            "SELECT jsonb_build_object('id', id) AS body FROM ai_subscriptions \
             WHERE id = $1 FOR UPDATE",
        )
        .bind::<SqlUuid, _>(subscription_id)
        .get_result::<JsonRow>(conn)
        .optional()?
        .ok_or(AiSubscriptionError::NotFound)?;
        let mut subscription = load_subscription(conn, subscription_id)?;
        authorize_customer_usage_visibility(
            subscription.customer_org_id,
            subscription.customer_branch_id,
            authorized_org_id,
            authorized_branch_id,
        )?;
        let now = Utc::now();
        rollover_if_needed(conn, &mut subscription, now)?;
        let bucket_row: JsonRow = diesel::sql_query(
            "SELECT jsonb_build_object(\
             'included_remaining', COALESCE(SUM(CASE WHEN kind = 'included' \
                 AND period_start = $2 THEN remaining_units ELSE 0 END), 0)::bigint, \
             'included_consumed', COALESCE(SUM(CASE WHEN kind = 'included' \
                 AND period_start = $2 THEN consumed_units ELSE 0 END), 0)::bigint, \
             'prepaid_remaining', COALESCE(SUM(CASE WHEN kind = 'prepaid' \
                 THEN remaining_units ELSE 0 END), 0)::bigint) AS body \
             FROM ai_credit_buckets \
             WHERE subscription_id = $1 AND status = 'active' \
               AND (expires_at IS NULL OR expires_at > $3)",
        )
        .bind::<SqlUuid, _>(subscription.id)
        .bind::<Timestamptz, _>(subscription.period_start)
        .bind::<Timestamptz, _>(now)
        .get_result::<JsonRow>(conn)?;
        let remaining_included_bucket = bucket_row
            .body
            .get("included_remaining")
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0);
        let included_consumed_bucket = bucket_row
            .body
            .get("included_consumed")
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0);
        let prepaid_remaining = bucket_row
            .body
            .get("prepaid_remaining")
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0);
        let pending_row: JsonRow = diesel::sql_query(
            "SELECT jsonb_build_object('pending', COALESCE(SUM(reserved_units), 0)::bigint) AS body \
             FROM ai_usage_ledger \
             WHERE subscription_id = $1 AND state = 'pending_review' AND period_start = $2",
        )
        .bind::<SqlUuid, _>(subscription.id)
        .bind::<Timestamptz, _>(subscription.period_start)
        .get_result::<JsonRow>(conn)?;
        let pending_units = pending_row
            .body
            .get("pending")
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0);

        let balance = super::balance::included_balance(
            subscription.included_units.unwrap_or(0),
            included_consumed_bucket,
            remaining_included_bucket,
        );
        let remaining_included = balance.available;
        let used_included = balance.used;
        let hard_cap_remaining = match subscription.hard_cap_units {
            Some(cap) => {
                let used: JsonRow = diesel::sql_query(
                    "SELECT jsonb_build_object('used', COALESCE(SUM(\
                     CASE WHEN accepted_units IS NOT NULL THEN accepted_units ELSE reserved_units END), 0)::bigint) AS body \
                     FROM ai_usage_ledger \
                     WHERE subscription_id = $1 AND period_start = $2 \
                       AND billable_source_type = 'provider_paid' \
                       AND state IN ('reserved', 'settled', 'pending_review')",
                )
                .bind::<SqlUuid, _>(subscription.id)
                .bind::<Timestamptz, _>(subscription.period_start)
                .get_result::<JsonRow>(conn)?;
                let used_now = used
                    .body
                    .get("used")
                    .and_then(serde_json::Value::as_i64)
                    .unwrap_or(0);
                Some(cap.saturating_sub(used_now).max(0))
            }
            None => None,
        };
        parse_timezone(&subscription.reset_timezone)?;
        let next_charge_included = if subscription.allowance_mode == AiAllowanceMode::Unlimited {
            remaining_included.max(1)
        } else {
            remaining_included
        };
        let next_charge = if subscription.status != AiSubscriptionStatus::Active {
            AiNextUseCharge::Blocked {
                reason: "subscription_inactive".to_string(),
            }
        } else {
            next_use_charge(
                key_ownership,
                next_charge_included,
                prepaid_remaining,
                subscription.overage_consent,
                subscription.revision.overage_rate_micros_per_unit,
                hard_cap_remaining,
                &subscription.revision.currency,
                subscription.revision.platform_fee_micros_per_unit,
            )
        };
        let meter = allowance_meter(
            subscription.allowance_mode,
            subscription.included_units,
            used_included,
        )
        .map(|mut meter| {
            meter.remaining_units = remaining_included;
            meter
        });
        Ok(AiUsageVisibility {
            subscription_id: subscription.id,
            customer_org_id: subscription.customer_org_id,
            seller_org_id: subscription.seller_org_id,
            provider_org_id: subscription.seller_org_id,
            bot_id: subscription.bot_id,
            offer_id: subscription.offer_id,
            rate_revision_id: subscription.rate_revision_id,
            sku: subscription.revision.sku,
            status: subscription.status,
            as_of: now,
            period_start: subscription.period_start,
            period_end: subscription.period_end,
            reset_timezone: subscription.reset_timezone,
            allowance_mode: subscription.allowance_mode,
            included_units: subscription.included_units,
            allowance_meter: meter,
            used_included_units: used_included,
            remaining_included_units: remaining_included,
            prepaid_remaining_units: prepaid_remaining,
            total_remaining_units: remaining_included.saturating_add(prepaid_remaining),
            unlimited_advertised: advertised_unlimited(
                subscription.allowance_mode,
                subscription.hard_cap_units,
            ),
            hard_cap_units: subscription.hard_cap_units,
            hard_cap_remaining_units: hard_cap_remaining,
            overage_consented: subscription.overage_consent,
            overage_rate_micros_per_unit: subscription.revision.overage_rate_micros_per_unit,
            currency: subscription.revision.currency,
            key_ownership,
            next_use_charge: next_charge,
            platform_fee_micros_per_unit: subscription.revision.platform_fee_micros_per_unit,
            topup_review_pending_units: pending_units,
            provider_can_view_prompts: false,
        })
    })
}

pub fn provider_usage_summary(
    pool: &botlib::db_pool::DbPool,
    seller_org_id: Uuid,
    period_start: DateTime<Utc>,
    period_end: DateTime<Utc>,
) -> Result<ProviderUsageSummary, AiSubscriptionError> {
    if seller_org_id.is_nil() || period_end <= period_start {
        return Err(AiSubscriptionError::Validation(
            "provider usage summary requires a seller and a valid period",
        ));
    }
    let mut conn = open_conn(pool)?;
    let rows = diesel::sql_query(
        "SELECT jsonb_build_object(\
         'bot_id', bot_id, 'model_id', model_id, \
         'billable_source_type', billable_source_type, \
         'metric_component', metric_component, \
         'accepted_units', COALESCE(SUM(COALESCE(accepted_units, 0)), 0)::bigint, \
         'charge_micros', COALESCE(SUM(charge_micros), 0)::bigint, \
         'platform_fee_micros', COALESCE(SUM(platform_fee_micros), 0)::bigint, \
         'currency', currency) AS body \
         FROM ai_usage_ledger \
         WHERE seller_org_id = $1 AND state = 'settled' \
           AND source_timestamp >= $2 AND source_timestamp < $3 \
         GROUP BY bot_id, model_id, billable_source_type, metric_component, currency \
         ORDER BY bot_id, model_id, billable_source_type, metric_component, currency",
    )
    .bind::<SqlUuid, _>(seller_org_id)
    .bind::<Timestamptz, _>(period_start)
    .bind::<Timestamptz, _>(period_end)
    .load::<JsonRow>(&mut conn)?;
    let mut parsed_rows = Vec::with_capacity(rows.len());
    let mut totals: BTreeMap<String, (i64, i64, i64)> = BTreeMap::new();
    for row in rows {
        #[derive(serde::Deserialize)]
        struct ProviderRowJson {
            bot_id: Uuid,
            model_id: String,
            billable_source_type: String,
            metric_component: String,
            accepted_units: i64,
            charge_micros: i64,
            platform_fee_micros: i64,
            currency: String,
        }
        let parsed: ProviderRowJson = decode_json(row.body, "provider_usage_row")?;
        let source = BillableSourceType::parse(&parsed.billable_source_type)?;
        let entry = totals.entry(parsed.currency.clone()).or_insert((0, 0, 0));
        entry.0 = entry.0.saturating_add(parsed.accepted_units);
        entry.1 = entry.1.saturating_add(parsed.charge_micros);
        entry.2 = entry.2.saturating_add(parsed.platform_fee_micros);
        parsed_rows.push(ProviderUsageRow {
            bot_id: parsed.bot_id,
            model_id: parsed.model_id,
            billable_source_type: source,
            metric_component: parsed.metric_component,
            accepted_units: parsed.accepted_units,
            charge_micros: parsed.charge_micros,
            platform_fee_micros: parsed.platform_fee_micros,
            currency: parsed.currency,
        });
    }
    let totals_by_currency = totals
        .into_iter()
        .map(|(currency, (units, charge, platform_fee))| ProviderUsageCurrencyTotal {
            currency,
            accepted_units: units,
            charge_micros: charge,
            platform_fee_micros: platform_fee,
        })
        .collect();
    Ok(ProviderUsageSummary {
        seller_org_id,
        as_of: Utc::now(),
        period_start,
        period_end,
        rows: parsed_rows,
        totals_by_currency,
        includes_prompt_content: false,
    })
}

#[cfg(test)]
mod customer_usage_visibility_tests {
    use super::*;

    #[test]
    fn detailed_usage_is_limited_to_the_exact_customer_branch() {
        let customer_org = Uuid::from_u128(1);
        let customer_branch = Uuid::from_u128(2);
        let seller_org = Uuid::from_u128(3);
        let sibling_branch = Uuid::from_u128(4);
        let unrelated_org = Uuid::from_u128(5);

        assert!(authorize_customer_usage_visibility(
            customer_org,
            customer_branch,
            customer_org,
            customer_branch,
        )
        .is_ok());
        // The seller receives aggregate totals through provider_usage_summary,
        // never this subscription's balance, consent, bot, or key ownership.
        assert!(authorize_customer_usage_visibility(
            customer_org,
            customer_branch,
            seller_org,
            Uuid::from_u128(6),
        )
        .is_err());
        assert!(authorize_customer_usage_visibility(
            customer_org,
            customer_branch,
            customer_org,
            sibling_branch,
        )
        .is_err());
        assert!(authorize_customer_usage_visibility(
            customer_org,
            customer_branch,
            unrelated_org,
            Uuid::from_u128(7),
        )
        .is_err());
        assert!(authorize_customer_usage_visibility(
            customer_org,
            customer_branch,
            Uuid::nil(),
            customer_branch,
        )
        .is_err());
    }
}
