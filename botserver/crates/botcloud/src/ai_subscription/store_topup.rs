use crate::ai_subscription::errors::{AiAuthorizationError, AiSubscriptionError};
use crate::ai_subscription::policy::{compute_expiry, normalize_currency};
use crate::ai_subscription::store_common::{decode_json, open_conn, IdRow, JsonRow};
use crate::ai_subscription::store_offers::load_credit_pack;
use crate::ai_subscription::store_subscriptions::load_subscription;
use crate::ai_subscription::types::{
    AiAdjustmentKind, AiCreditAdjustmentResult, AiSubscriptionStatus, AiTopupResult,
    CreditAdjustmentRequest, VerifiedTopupPayment,
};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Bool, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde::Deserialize;
use uuid::Uuid;

#[derive(Deserialize)]
struct ExistingSettlement {
    id: Uuid,
    bucket_id: Uuid,
    units: i64,
    currency: String,
    customer_org_id: Uuid,
    provider_org_id: Uuid,
    subscription_id: Uuid,
    amount_micros: i64,
    expires_at: Option<chrono::DateTime<chrono::Utc>>,
}

fn load_settlement_by_payment(
    conn: &mut diesel::PgConnection,
    payment: &VerifiedTopupPayment,
) -> Result<Option<ExistingSettlement>, AiSubscriptionError> {
    let row: Option<JsonRow> = diesel::sql_query(
        "SELECT jsonb_build_object(\
         'id', s.id, 'bucket_id', s.bucket_id, 'units', s.units, 'currency', s.currency, \
         'customer_org_id', s.customer_org_id, 'provider_org_id', s.provider_org_id, \
         'subscription_id', s.subscription_id, 'amount_micros', s.amount_micros, \
         'expires_at', b.expires_at) AS body \
         FROM ai_topup_settlements s \
         JOIN ai_credit_buckets b ON b.id = s.bucket_id \
         WHERE s.processor = $1 AND s.environment = $2 \
           AND s.settlement_account = $3 AND s.payment_id = $4",
    )
    .bind::<Text, _>(&payment.processor)
    .bind::<Text, _>(&payment.environment)
    .bind::<Text, _>(&payment.settlement_account)
    .bind::<Text, _>(&payment.payment_id)
    .get_result::<JsonRow>(conn)
    .optional()?;
    match row {
        Some(row) => Ok(Some(decode_json(row.body, "topup_settlement")?)),
        None => Ok(None),
    }
}

fn validate_topup_payment(payment: &VerifiedTopupPayment) -> Result<(), AiSubscriptionError> {
    if !payment.verified {
        return Err(AiAuthorizationError::PaymentNotVerified.into());
    }
    if payment.processor.trim().is_empty() || payment.processor.len() > 32 {
        return Err(AiSubscriptionError::Validation("processor must be 1..=32 characters"));
    }
    if payment.environment.trim().is_empty() || payment.environment.len() > 24 {
        return Err(AiSubscriptionError::Validation("environment must be 1..=24 characters"));
    }
    if payment.settlement_account.trim().is_empty() || payment.settlement_account.len() > 128 {
        return Err(AiSubscriptionError::Validation(
            "settlement_account must be 1..=128 characters",
        ));
    }
    if payment.payment_id.trim().is_empty() || payment.payment_id.len() > 255 {
        return Err(AiSubscriptionError::Validation("payment_id must be 1..=255 characters"));
    }
    if payment.customer_org_id.is_nil()
        || payment.provider_org_id.is_nil()
        || payment.subscription_id.is_nil()
        || payment.pack_id.is_nil()
    {
        return Err(AiSubscriptionError::Validation(
            "verified top-up requires customer, provider, subscription and pack ids",
        ));
    }
    if payment.amount_micros < 0 {
        return Err(AiSubscriptionError::Validation("top-up amount must be non-negative"));
    }
    normalize_currency(&payment.currency)?;
    Ok(())
}

/// Post a top-up only after the payment processor has verified it (#4234).
/// Identity comes from the explicit verified customer/subscription/pack
/// mapping, never from an email or a default bot. The unique settlement key
/// makes replays and duplicate notifications a single financial effect.
pub fn apply_verified_topup(
    pool: &botlib::db_pool::DbPool,
    payment: &VerifiedTopupPayment,
) -> Result<AiTopupResult, AiSubscriptionError> {
    validate_topup_payment(payment)?;
    let currency = normalize_currency(&payment.currency)?;
    let mut conn = open_conn(pool)?;
    conn.build_transaction().run::<_, AiSubscriptionError>(|conn| {
        let pack = load_credit_pack(conn, payment.pack_id)?;
        let _: Option<JsonRow> = diesel::sql_query(
            "SELECT jsonb_build_object('id', id) AS body FROM ai_subscriptions \
             WHERE id = $1 FOR UPDATE",
        )
        .bind::<SqlUuid, _>(payment.subscription_id)
        .get_result::<JsonRow>(conn)
        .optional()?
        .ok_or(AiSubscriptionError::NotFound)?;
        let subscription = load_subscription(conn, payment.subscription_id)?;
        if subscription.customer_org_id != payment.customer_org_id
            || subscription.seller_org_id != payment.provider_org_id
            || subscription.offer_id != pack.offer_id
        {
            return Err(AiAuthorizationError::SellerMismatch.into());
        }
        if subscription.status == AiSubscriptionStatus::Canceled {
            return Err(AiSubscriptionError::Conflict);
        }
        if pack.provider_org_id != payment.provider_org_id
            || pack.currency != currency
            || subscription.revision.currency != currency
            || pack.price_micros != payment.amount_micros
        {
            return Err(AiSubscriptionError::PaymentMismatch);
        }
        if let Some(existing) = load_settlement_by_payment(conn, payment)? {
            if existing.customer_org_id != payment.customer_org_id
                || existing.provider_org_id != payment.provider_org_id
                || existing.subscription_id != payment.subscription_id
                || existing.amount_micros != payment.amount_micros
                || existing.currency != currency
            {
                return Err(AiSubscriptionError::PaymentMismatch);
            }
            return Ok(AiTopupResult {
                settlement_id: existing.id,
                bucket_id: existing.bucket_id,
                units: existing.units,
                currency: existing.currency,
                expires_at: existing.expires_at,
                replayed: true,
            });
        }
        let expires_at = compute_expiry(
            payment.paid_at,
            pack.expiry_policy,
            pack.expiry_days,
            subscription.period_end,
        )?;
        let idempotency_key = format!(
            "topup:{}:{}:{}:{}",
            payment.processor.trim(),
            payment.environment.trim(),
            payment.settlement_account.trim(),
            payment.payment_id.trim()
        );
        let bucket_id = Uuid::new_v4();
        let inserted_bucket: Option<IdRow> = diesel::sql_query(
            "INSERT INTO ai_credit_buckets \
             (id, subscription_id, customer_org_id, seller_org_id, offer_id, kind, \
              source_reference, total_units, remaining_units, reserved_units, consumed_units, \
              period_start, period_end, expires_at, status, idempotency_key) \
             VALUES ($1,$2,$3,$4,$5,'prepaid',$6,$7,$7,0,0,$8,$9,$10,'active',$11) \
             ON CONFLICT (idempotency_key) DO NOTHING RETURNING id",
        )
        .bind::<SqlUuid, _>(bucket_id)
        .bind::<SqlUuid, _>(subscription.id)
        .bind::<SqlUuid, _>(subscription.customer_org_id)
        .bind::<SqlUuid, _>(subscription.seller_org_id)
        .bind::<Nullable<SqlUuid>, _>(Some(subscription.offer_id))
        .bind::<Nullable<Text>, _>(Some(format!("pack:{}", pack.sku)))
        .bind::<BigInt, _>(pack.units)
        .bind::<Timestamptz, _>(subscription.period_start)
        .bind::<Timestamptz, _>(subscription.period_end)
        .bind::<Nullable<Timestamptz>, _>(expires_at)
        .bind::<Text, _>(&idempotency_key)
        .get_result::<IdRow>(conn)
        .optional()?;
        let Some(inserted_bucket) = inserted_bucket else {
            let existing = load_settlement_by_payment(conn, payment)?
                .ok_or(AiSubscriptionError::Conflict)?;
            return Ok(AiTopupResult {
                settlement_id: existing.id,
                bucket_id: existing.bucket_id,
                units: existing.units,
                currency: existing.currency,
                expires_at: existing.expires_at,
                replayed: true,
            });
        };
        let settlement_id = Uuid::new_v4();
        let inserted_settlement: Option<IdRow> = diesel::sql_query(
            "INSERT INTO ai_topup_settlements \
             (id, processor, environment, settlement_account, payment_id, customer_org_id, \
              provider_org_id, subscription_id, pack_id, bucket_id, units, amount_micros, \
              currency, status, paid_at) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,'posted',$14) \
             ON CONFLICT (processor, environment, settlement_account, payment_id) \
             DO NOTHING RETURNING id",
        )
        .bind::<SqlUuid, _>(settlement_id)
        .bind::<Text, _>(payment.processor.trim())
        .bind::<Text, _>(payment.environment.trim())
        .bind::<Text, _>(payment.settlement_account.trim())
        .bind::<Text, _>(payment.payment_id.trim())
        .bind::<SqlUuid, _>(subscription.customer_org_id)
        .bind::<SqlUuid, _>(subscription.seller_org_id)
        .bind::<SqlUuid, _>(subscription.id)
        .bind::<SqlUuid, _>(pack.id)
        .bind::<SqlUuid, _>(inserted_bucket.id)
        .bind::<BigInt, _>(pack.units)
        .bind::<BigInt, _>(payment.amount_micros)
        .bind::<Text, _>(&currency)
        .bind::<Timestamptz, _>(payment.paid_at)
        .get_result::<IdRow>(conn)
        .optional()?;
        let Some(inserted_settlement) = inserted_settlement else {
            return Err(AiSubscriptionError::Conflict);
        };
        Ok(AiTopupResult {
            settlement_id: inserted_settlement.id,
            bucket_id: inserted_bucket.id,
            units: pack.units,
            currency,
            expires_at,
            replayed: false,
        })
    })
}

#[derive(Deserialize)]
struct BucketState {
    subscription_id: Uuid,
    customer_org_id: Uuid,
    seller_org_id: Uuid,
    remaining_units: i64,
}

#[derive(Deserialize)]
struct ExistingAdjustment {
    id: Uuid,
    units_delta: i64,
}

pub fn apply_credit_adjustment(
    pool: &botlib::db_pool::DbPool,
    req: &CreditAdjustmentRequest,
) -> Result<AiCreditAdjustmentResult, AiSubscriptionError> {
    if req.idempotency_key.trim().is_empty() || req.idempotency_key.len() > 255 {
        return Err(AiSubscriptionError::Validation(
            "adjustment idempotency_key must be 1..=255 characters",
        ));
    }
    if req.reason.trim().is_empty() || req.reason.len() > 1024 {
        return Err(AiSubscriptionError::Validation(
            "adjustment reason must be non-empty and bounded",
        ));
    }
    if req.units_delta == 0 {
        return Err(AiSubscriptionError::Validation("adjustment must change units"));
    }
    let currency = match req.currency.as_deref() {
        Some(raw) => Some(normalize_currency(raw)?),
        None => None,
    };
    let mut conn = open_conn(pool)?;
    conn.build_transaction().run::<_, AiSubscriptionError>(|conn| {
        let _: Option<JsonRow> = diesel::sql_query(
            "SELECT jsonb_build_object('id', id) AS body FROM ai_credit_buckets \
             WHERE id = $1 FOR UPDATE",
        )
        .bind::<SqlUuid, _>(req.bucket_id)
        .get_result::<JsonRow>(conn)
        .optional()?
        .ok_or(AiSubscriptionError::NotFound)?;
        let row: JsonRow = diesel::sql_query(
            "SELECT jsonb_build_object(\
             'subscription_id', subscription_id, 'customer_org_id', customer_org_id, \
             'seller_org_id', seller_org_id, 'remaining_units', remaining_units) AS body \
             FROM ai_credit_buckets WHERE id = $1",
        )
        .bind::<SqlUuid, _>(req.bucket_id)
        .get_result::<JsonRow>(conn)?;
        let bucket: BucketState = decode_json(row.body, "credit_bucket")?;
        if bucket.subscription_id != req.subscription_id
            || bucket.customer_org_id != req.customer_org_id
            || bucket.seller_org_id != req.seller_org_id
        {
            return Err(AiAuthorizationError::Forbidden.into());
        }
        let existing: Option<JsonRow> = diesel::sql_query(
            "SELECT jsonb_build_object('id', id, 'units_delta', units_delta) AS body \
             FROM ai_credit_adjustments WHERE idempotency_key = $1",
        )
        .bind::<Text, _>(&req.idempotency_key)
        .get_result::<JsonRow>(conn)
        .optional()?;
        if let Some(row) = existing {
            let prior: ExistingAdjustment = decode_json(row.body, "credit_adjustment")?;
            return Ok(AiCreditAdjustmentResult {
                adjustment_id: prior.id,
                bucket_id: req.bucket_id,
                units_delta: prior.units_delta,
                remaining_units: bucket.remaining_units,
                replayed: true,
            });
        }
        let delta = match req.kind {
            AiAdjustmentKind::Expiry => -bucket.remaining_units,
            AiAdjustmentKind::Refund => {
                if req.units_delta > 0 {
                    return Err(AiSubscriptionError::Validation(
                        "refund adjustment must not add credits",
                    ));
                }
                req.units_delta.max(-bucket.remaining_units)
            }
            AiAdjustmentKind::Correction => {
                if req.units_delta < 0 {
                    req.units_delta.max(-bucket.remaining_units)
                } else {
                    req.units_delta
                }
            }
        };
        let expire = req.kind == AiAdjustmentKind::Expiry;
        if delta != 0 || expire {
            let updated = diesel::sql_query(
                "UPDATE ai_credit_buckets \
                 SET remaining_units = remaining_units + $2, \
                     total_units = total_units + $2, \
                     status = CASE WHEN $3 THEN 'expired' ELSE status END, \
                     updated_at = NOW() \
                 WHERE id = $1 AND remaining_units + $2 >= 0 AND total_units + $2 >= 0",
            )
            .bind::<SqlUuid, _>(req.bucket_id)
            .bind::<BigInt, _>(delta)
            .bind::<Bool, _>(expire)
            .execute(conn)?;
            if updated != 1 {
                return Err(AiSubscriptionError::Conflict);
            }
        }
        let adjustment_id = Uuid::new_v4();
        let inserted: Option<IdRow> = diesel::sql_query(
            "INSERT INTO ai_credit_adjustments \
             (id, settlement_id, bucket_id, subscription_id, customer_org_id, seller_org_id, \
              kind, units_delta, currency, reason, actor_user_id, idempotency_key) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12) \
             ON CONFLICT (idempotency_key) DO NOTHING RETURNING id",
        )
        .bind::<SqlUuid, _>(adjustment_id)
        .bind::<Nullable<SqlUuid>, _>(req.settlement_id)
        .bind::<Nullable<SqlUuid>, _>(Some(req.bucket_id))
        .bind::<SqlUuid, _>(req.subscription_id)
        .bind::<SqlUuid, _>(req.customer_org_id)
        .bind::<SqlUuid, _>(req.seller_org_id)
        .bind::<Text, _>(req.kind.as_str())
        .bind::<BigInt, _>(delta)
        .bind::<Nullable<Text>, _>(currency.as_deref())
        .bind::<Text, _>(req.reason.trim())
        .bind::<Nullable<SqlUuid>, _>(req.actor_user_id)
        .bind::<Text, _>(&req.idempotency_key)
        .get_result::<IdRow>(conn)
        .optional()?;
        let Some(inserted) = inserted else {
            return Err(AiSubscriptionError::Conflict);
        };
        if req.kind == AiAdjustmentKind::Refund && bucket.remaining_units + delta == 0 {
            if let Some(settlement_id) = req.settlement_id {
                diesel::sql_query(
                    "UPDATE ai_topup_settlements SET status = 'refunded', updated_at = NOW() \
                     WHERE id = $1",
                )
                .bind::<SqlUuid, _>(settlement_id)
                .execute(conn)?;
            }
        }
        Ok(AiCreditAdjustmentResult {
            adjustment_id: inserted.id,
            bucket_id: req.bucket_id,
            units_delta: delta,
            remaining_units: bucket.remaining_units + delta,
            replayed: false,
        })
    })
}
