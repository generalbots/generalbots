use crate::ai_subscription::errors::{AiAuthorizationError, AiSubscriptionError};
use crate::ai_subscription::policy::period_for;
use crate::ai_subscription::store_common::{decode_json, open_conn, JsonRow};
use crate::ai_subscription::store_offers::{
    load_current_revision, load_revision_by_id,
};
use crate::ai_subscription::types::{
    AiAllowanceMode, AiResetPeriod, AiSubscription, AiSubscriptionStatus,
    CreateSubscriptionRequest, KeyOwnership, ResolvedBillableSource,
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Bool, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde::Deserialize;
use uuid::Uuid;

const SUBSCRIPTION_JSON: &str = "jsonb_build_object(\
    'id', s.id, 'customer_org_id', s.customer_org_id, \
    'customer_branch_id', s.customer_branch_id, 'seller_org_id', s.seller_org_id, \
    'offer_id', s.offer_id, 'rate_revision_id', s.rate_revision_id, \
    'bot_id', s.bot_id, 'status', s.status, 'allowance_mode', s.allowance_mode, \
    'included_units', s.included_units, 'hard_cap_units', s.hard_cap_units, \
    'reset_period', s.reset_period, 'reset_timezone', s.reset_timezone, \
    'overage_consent', s.overage_consent, 'period_start', s.period_start, \
    'period_end', s.period_end) AS body";

#[derive(Deserialize)]
struct SubscriptionBase {
    id: Uuid,
    customer_org_id: Uuid,
    customer_branch_id: Uuid,
    seller_org_id: Uuid,
    offer_id: Uuid,
    rate_revision_id: Uuid,
    bot_id: Uuid,
    status: AiSubscriptionStatus,
    allowance_mode: AiAllowanceMode,
    included_units: Option<i64>,
    hard_cap_units: Option<i64>,
    reset_period: AiResetPeriod,
    reset_timezone: String,
    overage_consent: bool,
    period_start: DateTime<Utc>,
    period_end: DateTime<Utc>,
}

pub(crate) fn load_subscription(
    conn: &mut diesel::PgConnection,
    subscription_id: Uuid,
) -> Result<AiSubscription, AiSubscriptionError> {
    let sql = format!("SELECT {SUBSCRIPTION_JSON} FROM ai_subscriptions s WHERE s.id = $1");
    let row: JsonRow = diesel::sql_query(&sql)
        .bind::<SqlUuid, _>(subscription_id)
        .get_result::<JsonRow>(conn)
        .optional()?
        .ok_or(AiSubscriptionError::NotFound)?;
    let base: SubscriptionBase = decode_json(row.body, "subscription")?;
    let revision = load_revision_by_id(conn, base.rate_revision_id)?;
    Ok(AiSubscription {
        id: base.id,
        customer_org_id: base.customer_org_id,
        customer_branch_id: base.customer_branch_id,
        seller_org_id: base.seller_org_id,
        offer_id: base.offer_id,
        rate_revision_id: base.rate_revision_id,
        bot_id: base.bot_id,
        status: base.status,
        allowance_mode: base.allowance_mode,
        included_units: base.included_units,
        hard_cap_units: base.hard_cap_units,
        reset_period: base.reset_period,
        reset_timezone: base.reset_timezone,
        overage_consent: base.overage_consent,
        period_start: base.period_start,
        period_end: base.period_end,
        revision,
    })
}

fn verify_bot_scope(
    conn: &mut diesel::PgConnection,
    bot_id: Uuid,
    customer_branch_id: Uuid,
    customer_org_id: Uuid,
) -> Result<(), AiSubscriptionError> {
    let row: Option<JsonRow> = diesel::sql_query(
        "SELECT jsonb_build_object(\
         'branch_ok', (b.branch_id = $2), \
         'org_ok', (COALESCE(br.org_id, b.org_id) = $3)) AS body \
         FROM bots b LEFT JOIN branches br ON br.id = b.branch_id \
         WHERE b.id = $1 AND b.is_active IS NOT FALSE LIMIT 1",
    )
    .bind::<SqlUuid, _>(bot_id)
    .bind::<SqlUuid, _>(customer_branch_id)
    .bind::<SqlUuid, _>(customer_org_id)
    .get_result::<JsonRow>(conn)
    .optional()?;
    let Some(row) = row else {
        return Err(AiAuthorizationError::BotOutsideCustomer.into());
    };
    let branch_ok = row
        .body
        .get("branch_ok")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    let org_ok = row
        .body
        .get("org_ok")
        .and_then(serde_json::Value::as_bool)
        .unwrap_or(false);
    if branch_ok && org_ok {
        Ok(())
    } else {
        Err(AiAuthorizationError::BotOutsideCustomer.into())
    }
}

fn ensure_included_bucket(
    conn: &mut diesel::PgConnection,
    subscription: &AiSubscription,
) -> Result<(), AiSubscriptionError> {
    let AiAllowanceMode::Limited = subscription.allowance_mode else {
        return Ok(());
    };
    let Some(units) = subscription.included_units else {
        return Ok(());
    };
    if units <= 0 {
        return Ok(());
    }
    let bucket_id = Uuid::new_v4();
    let key = format!(
        "included:{}:{}",
        subscription.id,
        subscription.period_start.timestamp()
    );
    diesel::sql_query(
        "INSERT INTO ai_credit_buckets \
         (id, subscription_id, customer_org_id, seller_org_id, offer_id, kind, \
          source_reference, total_units, remaining_units, reserved_units, consumed_units, \
          period_start, period_end, status, idempotency_key) \
         VALUES ($1,$2,$3,$4,$5,'included',$6,$7,$7,0,0,$8,$9,'active',$10) \
         ON CONFLICT (idempotency_key) DO NOTHING",
    )
    .bind::<SqlUuid, _>(bucket_id)
    .bind::<SqlUuid, _>(subscription.id)
    .bind::<SqlUuid, _>(subscription.customer_org_id)
    .bind::<SqlUuid, _>(subscription.seller_org_id)
    .bind::<Nullable<SqlUuid>, _>(Some(subscription.offer_id))
    .bind::<Nullable<Text>, _>(Some(format!("allowance:rev:{}", subscription.rate_revision_id)))
    .bind::<BigInt, _>(units)
    .bind::<Timestamptz, _>(subscription.period_start)
    .bind::<Timestamptz, _>(subscription.period_end)
    .bind::<Text, _>(&key)
    .execute(conn)?;
    Ok(())
}

#[derive(Deserialize)]
struct QuotedRevision {
    offer_id: Uuid,
    offer_revision_id: Uuid,
    provider_org_id: Uuid,
    customer_org_id: Option<Uuid>,
}

pub fn create_subscription(
    pool: &botlib::db_pool::DbPool,
    req: &CreateSubscriptionRequest,
) -> Result<AiSubscription, AiSubscriptionError> {
    if req.offer_id.is_nil()
        || req.customer_org_id.is_nil()
        || req.customer_branch_id.is_nil()
        || req.bot_id.is_nil()
    {
        return Err(AiSubscriptionError::Validation(
            "subscription requires offer, customer and bot ids",
        ));
    }
    let mut conn = open_conn(pool)?;
    conn.build_transaction().run::<_, AiSubscriptionError, _>(|conn| {
        verify_bot_scope(
            conn,
            req.bot_id,
            req.customer_branch_id,
            req.customer_org_id,
        )?;
        let revision = match req.quote_id {
            Some(quote_id) => {
                let row: JsonRow = diesel::sql_query(
                    "SELECT jsonb_build_object(\
                     'offer_id', offer_id, 'offer_revision_id', offer_revision_id, \
                     'provider_org_id', provider_org_id, 'customer_org_id', customer_org_id) AS body \
                     FROM ai_quotes WHERE id = $1",
                )
                .bind::<SqlUuid, _>(quote_id)
                .get_result::<JsonRow>(conn)
                .optional()?
                .ok_or(AiSubscriptionError::NotFound)?;
                let quoted: QuotedRevision = decode_json(row.body, "quote")?;
                if quoted.offer_id != req.offer_id {
                    return Err(AiAuthorizationError::SellerMismatch.into());
                }
                if let Some(quoted_customer) = quoted.customer_org_id {
                    if quoted_customer != req.customer_org_id {
                        return Err(AiAuthorizationError::Forbidden.into());
                    }
                }
                let revision = load_revision_by_id(conn, quoted.offer_revision_id)?;
                if revision.offer_id != quoted.offer_id
                    || revision.provider_org_id != quoted.provider_org_id
                {
                    return Err(AiAuthorizationError::SellerMismatch.into());
                }
                revision
            }
            None => load_current_revision(conn, req.offer_id)?,
        };
        let (period_start, period_end) =
            period_for(Utc::now(), revision.reset_period, &revision.reset_timezone)?;
        let subscription_id = Uuid::new_v4();
        diesel::sql_query(
            "INSERT INTO ai_subscriptions \
             (id, customer_org_id, customer_branch_id, seller_org_id, offer_id, \
              rate_revision_id, bot_id, status, allowance_mode, included_units, \
              hard_cap_units, reset_period, reset_timezone, overage_consent, \
              period_start, period_end) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,'active',$8,$9,$10,$11,$12,FALSE,$13,$14)",
        )
        .bind::<SqlUuid, _>(subscription_id)
        .bind::<SqlUuid, _>(req.customer_org_id)
        .bind::<SqlUuid, _>(req.customer_branch_id)
        .bind::<SqlUuid, _>(revision.provider_org_id)
        .bind::<SqlUuid, _>(revision.offer_id)
        .bind::<SqlUuid, _>(revision.id)
        .bind::<SqlUuid, _>(req.bot_id)
        .bind::<Text, _>(revision.allowance_mode.as_str())
        .bind::<Nullable<BigInt>, _>(revision.included_units)
        .bind::<Nullable<BigInt>, _>(revision.hard_cap_units)
        .bind::<Text, _>(revision.reset_period.as_str())
        .bind::<Text, _>(&revision.reset_timezone)
        .bind::<Timestamptz, _>(period_start)
        .bind::<Timestamptz, _>(period_end)
        .execute(conn)?;
        let subscription = load_subscription(conn, subscription_id)?;
        ensure_included_bucket(conn, &subscription)?;
        Ok(subscription)
    })
}

fn expire_due_buckets(
    conn: &mut diesel::PgConnection,
    subscription_id: Uuid,
    now: DateTime<Utc>,
) -> Result<(), AiSubscriptionError> {
    let rows = diesel::sql_query(
        "SELECT jsonb_build_object(\
         'id', id, 'remaining_units', remaining_units, 'customer_org_id', customer_org_id, \
         'seller_org_id', seller_org_id, 'currency', (SELECT currency FROM ai_offer_revisions \
         WHERE id = (SELECT rate_revision_id FROM ai_subscriptions WHERE id = $1))) AS body \
         FROM ai_credit_buckets \
         WHERE subscription_id = $1 AND status = 'active' \
           AND ((kind = 'included' AND period_end <= $2) \
             OR (kind != 'included' AND expires_at <= $2)) FOR UPDATE",
    )
    .bind::<SqlUuid, _>(subscription_id)
    .bind::<Timestamptz, _>(now)
    .load::<JsonRow>(conn)?;
    for row in rows {
        let Some(bucket_id) = row
            .body
            .get("id")
            .and_then(serde_json::Value::as_str)
            .and_then(|v| Uuid::parse_str(v).ok())
        else {
            continue;
        };
        let remaining = row
            .body
            .get("remaining_units")
            .and_then(serde_json::Value::as_i64)
            .unwrap_or(0);
        let currency = row
            .body
            .get("currency")
            .and_then(serde_json::Value::as_str)
            .map(str::to_string);
        let updated = diesel::sql_query(
            "UPDATE ai_credit_buckets SET status = 'expired', remaining_units = 0, \
             total_units = total_units - remaining_units, updated_at = NOW() \
             WHERE id = $1 AND status = 'active'",
        )
        .bind::<SqlUuid, _>(bucket_id)
        .execute(conn)?;
        if updated != 1 {
            return Err(AiSubscriptionError::Conflict);
        }
        let key = format!("expiry:bucket:{bucket_id}");
        diesel::sql_query(
            "INSERT INTO ai_credit_adjustments \
             (id, bucket_id, subscription_id, customer_org_id, seller_org_id, kind, \
              units_delta, currency, reason, idempotency_key) \
             VALUES ($1,$2,$3,$4,$5,'expiry',$6,$7,'credit_expiry',$8)",
        )
        .bind::<SqlUuid, _>(Uuid::new_v4())
        .bind::<SqlUuid, _>(bucket_id)
        .bind::<SqlUuid, _>(subscription_id)
        .bind::<SqlUuid, _>(
            row.body
                .get("customer_org_id")
                .and_then(serde_json::Value::as_str)
                .and_then(|v| Uuid::parse_str(v).ok())
                .unwrap_or(Uuid::nil()),
        )
        .bind::<SqlUuid, _>(
            row.body
                .get("seller_org_id")
                .and_then(serde_json::Value::as_str)
                .and_then(|v| Uuid::parse_str(v).ok())
                .unwrap_or(Uuid::nil()),
        )
        .bind::<BigInt, _>(remaining.saturating_neg())
        .bind::<Nullable<Text>, _>(currency.as_deref())
        .bind::<Text, _>(&key)
        .execute(conn)?;
    }
    Ok(())
}

pub(crate) fn rollover_if_needed(
    conn: &mut diesel::PgConnection,
    subscription: &mut AiSubscription,
    now: DateTime<Utc>,
) -> Result<bool, AiSubscriptionError> {
    let mut changed = false;
    if now >= subscription.period_end {
        let (period_start, period_end) = period_for(
            now,
            subscription.reset_period,
            &subscription.reset_timezone,
        )?;
        diesel::sql_query(
            "UPDATE ai_subscriptions SET period_start = $2, period_end = $3, updated_at = NOW() \
             WHERE id = $1",
        )
        .bind::<SqlUuid, _>(subscription.id)
        .bind::<Timestamptz, _>(period_start)
        .bind::<Timestamptz, _>(period_end)
        .execute(conn)?;
        subscription.period_start = period_start;
        subscription.period_end = period_end;
        ensure_included_bucket(conn, subscription)?;
        changed = true;
    }
    expire_due_buckets(conn, subscription.id, now)?;
    Ok(changed)
}

pub(crate) fn hard_cap_used(
    conn: &mut diesel::PgConnection,
    subscription: &AiSubscription,
) -> Result<i64, AiSubscriptionError> {
    let row: JsonRow = diesel::sql_query(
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
    Ok(row
        .body
        .get("used")
        .and_then(serde_json::Value::as_i64)
        .unwrap_or(0))
}

pub fn set_overage_consent(
    pool: &botlib::db_pool::DbPool,
    subscription_id: Uuid,
    customer_org_id: Uuid,
    consent: bool,
) -> Result<AiSubscription, AiSubscriptionError> {
    let mut conn = open_conn(pool)?;
    conn.build_transaction().run::<_, AiSubscriptionError, _>(|conn| {
        let existing = load_subscription(conn, subscription_id)?;
        if existing.customer_org_id != customer_org_id {
            return Err(AiAuthorizationError::Forbidden.into());
        }
        if existing.status == AiSubscriptionStatus::Canceled {
            return Err(AiSubscriptionError::Conflict);
        }
        if consent && !existing.revision.overage_opt_in_allowed {
            return Err(AiSubscriptionError::Validation(
                "this offer does not allow overage opt-in",
            ));
        }
        diesel::sql_query(
            "UPDATE ai_subscriptions SET overage_consent = $2, \
             overage_consent_at = CASE WHEN $2 THEN NOW() ELSE NULL END, updated_at = NOW() \
             WHERE id = $1",
        )
        .bind::<SqlUuid, _>(subscription_id)
        .bind::<Bool, _>(consent)
        .execute(conn)?;
        load_subscription(conn, subscription_id)
    })
}

/// Active subscription attached to a bot, used by the hosted inference path
/// to reserve against the customer's AI allowance before a provider call.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ActiveBotSubscription {
    pub id: Uuid,
    pub customer_org_id: Uuid,
    pub customer_branch_id: Uuid,
}

#[derive(QueryableByName)]
struct ActiveBotSubscriptionRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    customer_org_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    customer_branch_id: Uuid,
}

pub fn active_subscription_for_bot(
    pool: &botlib::db_pool::DbPool,
    bot_id: Uuid,
) -> Result<Option<ActiveBotSubscription>, AiSubscriptionError> {
    if bot_id.is_nil() {
        return Ok(None);
    }
    let mut conn = open_conn(pool)?;
    let row = diesel::sql_query(
        "SELECT id, customer_org_id, customer_branch_id FROM ai_subscriptions \
         WHERE bot_id = $1 AND status = 'active' \
         ORDER BY created_at DESC, id DESC LIMIT 1",
    )
    .bind::<SqlUuid, _>(bot_id)
    .get_result::<ActiveBotSubscriptionRow>(&mut conn)
    .optional()?;
    Ok(row.map(|row| ActiveBotSubscription {
        id: row.id,
        customer_org_id: row.customer_org_id,
        customer_branch_id: row.customer_branch_id,
    }))
}

pub fn resolve_for_use(
    pool: &botlib::db_pool::DbPool,
    subscription_id: Uuid,
    customer_org_id: Uuid,
    customer_branch_id: Uuid,
    bot_id: Uuid,
    model_id: &str,
    provider: &str,
    key_ownership: KeyOwnership,
) -> Result<ResolvedBillableSource, AiSubscriptionError> {
    if subscription_id.is_nil() || customer_org_id.is_nil() || customer_branch_id.is_nil() {
        return Err(AiSubscriptionError::Validation(
            "subscription resolution requires customer account and subscription ids",
        ));
    }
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
        if subscription.customer_org_id != customer_org_id {
            return Err(AiAuthorizationError::Forbidden.into());
        }
        if subscription.customer_branch_id != customer_branch_id {
            return Err(AiAuthorizationError::BotOutsideCustomer.into());
        }
        rollover_if_needed(conn, &mut subscription, Utc::now())?;
        resolve_billable_source_in_tx(
            conn,
            subscription,
            bot_id,
            model_id,
            provider,
            key_ownership,
        )
    })
}

pub(crate) fn resolve_billable_source_in_tx(
    conn: &mut diesel::PgConnection,
    subscription: AiSubscription,
    bot_id: Uuid,
    model_id: &str,
    provider: &str,
    key_ownership: KeyOwnership,
) -> Result<ResolvedBillableSource, AiSubscriptionError> {
    if subscription.status != AiSubscriptionStatus::Active {
        return Err(AiSubscriptionError::Quota(
            crate::ai_subscription::errors::AiQuotaError::SubscriptionInactive,
        ));
    }
    if subscription.bot_id != bot_id {
        verify_bot_scope(
            conn,
            bot_id,
            subscription.customer_branch_id,
            subscription.customer_org_id,
        )?;
        return Err(AiAuthorizationError::BotOutsideCustomer.into());
    }
    verify_bot_scope(
        conn,
        bot_id,
        subscription.customer_branch_id,
        subscription.customer_org_id,
    )?;
    if model_id.trim().is_empty() || model_id.len() > 128 {
        return Err(AiSubscriptionError::Validation(
            "model_id must be 1..=128 characters",
        ));
    }
    if provider.trim().is_empty() || provider.len() > 64 {
        return Err(AiSubscriptionError::Validation(
            "provider must be 1..=64 characters",
        ));
    }
    if !provider
        .trim()
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
    {
        return Err(AiSubscriptionError::Validation(
            "provider must contain only alphanumeric, dash or underscore characters",
        ));
    }
    let seller_org_id = subscription.seller_org_id;
    let model_class = subscription.revision.model_class.clone();
    let billable_source_id = format!(
        "sub:{}:branch:{}:bot:{}:provider:{}:model:{}:owner:{}",
        subscription.id,
        subscription.customer_branch_id,
        bot_id,
        provider.trim(),
        model_id.trim(),
        key_ownership.as_source_type().as_str()
    );
    Ok(ResolvedBillableSource {
        subscription,
        seller_org_id,
        bot_id,
        model_id: model_id.trim().to_string(),
        model_class,
        provider: provider.trim().to_string(),
        key_ownership,
        billable_source_id,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ai_subscription::types::AiLedgerState;

    #[test]
    fn subscription_status_parse_accepts_canceled_spelling() {
        assert_eq!(
            AiSubscriptionStatus::parse("cancelled").ok(),
            Some(AiSubscriptionStatus::Canceled)
        );
        assert!(AiSubscriptionStatus::parse("nonsense").is_err());
    }

    #[test]
    fn ledger_state_is_serializable_across_replicas() {
        assert_eq!(AiLedgerState::PendingReview.as_str(), "pending_review");
        assert_eq!(
            AiLedgerState::parse("pending_review").ok(),
            Some(AiLedgerState::PendingReview)
        );
    }
}
