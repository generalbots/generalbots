use crate::ai_subscription::errors::{AiAuthorizationError, AiSubscriptionError, AiQuotaError};
use crate::ai_subscription::policy::{
    allocate_reservation, route_hosted_allowance, HostedAllowanceRouting, MAX_UNITS,
};
use crate::ai_subscription::store_common::{decode_json, open_conn, IdRow, JsonRow};
use crate::ai_subscription::store_subscriptions::{
    hard_cap_used, load_subscription, rollover_if_needed,
};
use crate::ai_subscription::types::{
    AiLedgerState, AiSubscription, AiSubscriptionStatus, BillableSourceType,
    LedgerEntryView, ReserveUsageRequest, ReserveUsageResult, ResolvedBillableSource,
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Int4, Jsonb, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde::Deserialize;
use serde_json::json;
use uuid::Uuid;

pub(crate) const LEDGER_JSON: &str = "jsonb_build_object(\
    'id', l.id, 'operation_id', l.operation_id, 'metric_component', l.metric_component, \
    'customer_org_id', l.customer_org_id, 'customer_branch_id', l.customer_branch_id, \
    'seller_org_id', l.seller_org_id, 'subscription_id', l.subscription_id, \
    'bot_id', l.bot_id, 'model_id', l.model_id, 'model_class', l.model_class, \
    'billable_source_type', l.billable_source_type, \
    'billable_source_id', l.billable_source_id, \
    'source_timestamp', l.source_timestamp, 'reserved_units', l.reserved_units, \
    'accepted_units', l.accepted_units, 'state', l.state, \
    'period_start', l.period_start, 'period_end', l.period_end, \
    'currency', l.currency, \
    'platform_fee_micros_per_unit', l.platform_fee_micros_per_unit, \
    'charge_micros', l.charge_micros, 'platform_fee_micros', l.platform_fee_micros) AS body";

#[derive(Debug, Clone, Deserialize)]
pub(crate) struct LedgerRecord {
    pub id: Uuid,
    pub operation_id: String,
    pub metric_component: String,
    pub customer_org_id: Uuid,
    pub customer_branch_id: Uuid,
    pub seller_org_id: Uuid,
    pub subscription_id: Option<Uuid>,
    pub bot_id: Uuid,
    pub model_id: String,
    pub model_class: String,
    pub billable_source_type: String,
    pub billable_source_id: String,
    pub source_timestamp: DateTime<Utc>,
    pub reserved_units: i64,
    pub accepted_units: Option<i64>,
    pub state: String,
    pub period_start: DateTime<Utc>,
    pub period_end: DateTime<Utc>,
    pub currency: String,
    pub platform_fee_micros_per_unit: i64,
    pub charge_micros: i64,
    pub platform_fee_micros: i64,
}

impl LedgerRecord {
    pub(crate) fn state(&self) -> Result<AiLedgerState, AiSubscriptionError> {
        AiLedgerState::parse(&self.state)
    }

    pub(crate) fn source_type(&self) -> Result<BillableSourceType, AiSubscriptionError> {
        BillableSourceType::parse(&self.billable_source_type)
    }

    pub(crate) fn view(self, replayed: bool) -> Result<LedgerEntryView, AiSubscriptionError> {
        let state = self.state()?;
        let source = self.source_type()?;
        Ok(LedgerEntryView {
            id: self.id,
            operation_id: self.operation_id,
            metric_component: self.metric_component,
            customer_org_id: self.customer_org_id,
            customer_branch_id: self.customer_branch_id,
            seller_org_id: self.seller_org_id,
            subscription_id: self.subscription_id,
            bot_id: self.bot_id,
            model_id: self.model_id,
            model_class: self.model_class,
            billable_source_type: source,
            billable_source_id: self.billable_source_id,
            source_timestamp: self.source_timestamp,
            reserved_units: self.reserved_units,
            accepted_units: self.accepted_units,
            state,
            period_start: self.period_start,
            period_end: self.period_end,
            currency: self.currency,
            charge_micros: self.charge_micros,
            platform_fee_micros: self.platform_fee_micros,
            replayed,
        })
    }
}

pub(crate) fn validate_usage_key(
    operation_id: &str,
    metric_component: &str,
) -> Result<(), AiSubscriptionError> {
    if operation_id.trim().is_empty() || operation_id.len() > 128 {
        return Err(AiSubscriptionError::Validation(
            "operation_id must be 1..=128 characters",
        ));
    }
    if !operation_id
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, ':' | '-' | '_' | '.' | '/'))
    {
        return Err(AiSubscriptionError::Validation(
            "operation_id contains unsupported characters",
        ));
    }
    if metric_component.trim().is_empty() || metric_component.len() > 32 {
        return Err(AiSubscriptionError::Validation(
            "metric_component must be 1..=32 characters",
        ));
    }
    if !metric_component
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '-'))
    {
        return Err(AiSubscriptionError::Validation(
            "metric_component contains unsupported characters",
        ));
    }
    Ok(())
}

pub(crate) fn load_ledger_record(
    conn: &mut diesel::PgConnection,
    operation_id: &str,
    metric_component: &str,
    for_update: bool,
) -> Result<Option<LedgerRecord>, AiSubscriptionError> {
    let lock = if for_update { " FOR UPDATE" } else { "" };
    let sql = format!(
        "SELECT {LEDGER_JSON} FROM ai_usage_ledger l \
         WHERE l.operation_id = $1 AND l.metric_component = $2{lock}"
    );
    let row: Option<JsonRow> = diesel::sql_query(&sql)
        .bind::<Text, _>(operation_id)
        .bind::<Text, _>(metric_component)
        .get_result::<JsonRow>(conn)
        .optional()?;
    match row {
        Some(row) => Ok(Some(decode_json(row.body, "usage_ledger")?)),
        None => Ok(None),
    }
}

fn replay_result(record: LedgerRecord, replayed: bool) -> Result<ReserveUsageResult, AiSubscriptionError> {
    let state = record.state()?;
    let source = record.source_type()?;
    Ok(ReserveUsageResult {
        ledger_id: record.id,
        operation_id: record.operation_id,
        metric_component: record.metric_component,
        state,
        replayed,
        reserved_units: record.reserved_units,
        accepted_units: record.accepted_units,
        billable_source_type: source,
        billable_source_id: record.billable_source_id,
        charge_micros: record.charge_micros,
        platform_fee_micros: record.platform_fee_micros,
        currency: record.currency,
        period_start: record.period_start,
        period_end: record.period_end,
    })
}

pub(crate) fn validate_existing_replay(
    existing: &LedgerRecord,
    subscription: &AiSubscription,
    resolved: &ResolvedBillableSource,
    req: &ReserveUsageRequest,
) -> Result<(), AiSubscriptionError> {
    if existing.subscription_id != Some(subscription.id)
        || existing.billable_source_id != resolved.billable_source_id
        || existing.customer_org_id != subscription.customer_org_id
        || existing.customer_branch_id != subscription.customer_branch_id
        || existing.seller_org_id != subscription.seller_org_id
        || existing.bot_id != resolved.bot_id
        || existing.model_id != resolved.model_id
        || existing.reserved_units != req.requested_units
    {
        return Err(AiSubscriptionError::Conflict);
    }
    Ok(())
}

#[derive(Deserialize)]
struct BucketRow {
    id: Uuid,
    kind: String,
    remaining_units: i64,
}

struct AllocationWrite {
    bucket_id: Option<Uuid>,
    kind: &'static str,
    units: i64,
    rate: i64,
    charge: i64,
}

pub fn reserve_usage(
    pool: &botlib::db_pool::DbPool,
    resolved: &ResolvedBillableSource,
    req: &ReserveUsageRequest,
) -> Result<ReserveUsageResult, AiSubscriptionError> {
    validate_usage_key(&req.operation_id, &req.metric_component)?;
    if req.requested_units <= 0 || req.requested_units > MAX_UNITS {
        return Err(AiQuotaError::InvalidAmount {
            requested: req.requested_units,
        }
        .into());
    }
    if req.subscription_id != resolved.subscription.id
        || req.bot_id != resolved.bot_id
        || req.model_id != resolved.model_id
        || req.provider != resolved.provider
    {
        return Err(AiAuthorizationError::Forbidden.into());
    }
    let mut conn = open_conn(pool)?;
    conn.build_transaction().run::<_, AiSubscriptionError, _>(|conn| {
        // Serialize all reservations for one subscription across replicas.
        diesel::sql_query(
            "SELECT jsonb_build_object('id', id) AS body FROM ai_subscriptions \
             WHERE id = $1 FOR UPDATE",
        )
        .bind::<SqlUuid, _>(resolved.subscription.id)
        .get_result::<JsonRow>(conn)
        .optional()?
        .ok_or(AiSubscriptionError::NotFound)?;
        let mut subscription = load_subscription(conn, resolved.subscription.id)?;
        if subscription.customer_org_id != resolved.subscription.customer_org_id
            || subscription.seller_org_id != resolved.seller_org_id
        {
            return Err(AiAuthorizationError::SellerMismatch.into());
        }
        if let Some(existing) =
            load_ledger_record(conn, &req.operation_id, &req.metric_component, true)?
        {
            validate_existing_replay(&existing, &subscription, resolved, req)?;
            return replay_result(existing, true);
        }
        if subscription.status != AiSubscriptionStatus::Active {
            return Err(AiQuotaError::SubscriptionInactive.into());
        }
        let now = Utc::now();
        rollover_if_needed(conn, &mut subscription, now)?;

        let late_usage = req.source_timestamp < subscription.period_start;
        let allocation_plan = if resolved.key_ownership.consumes_hosted_credits() {
            let hard_cap_remaining = match subscription.hard_cap_units {
                Some(cap) => {
                    let used = hard_cap_used(conn, &subscription)?;
                    Some(cap.saturating_sub(used).max(0))
                }
                None => None,
            };
            match route_hosted_allowance(subscription.allowance_mode) {
                HostedAllowanceRouting::BlockedUnknown => {
                    // An unpublished/unknown allowance must fail closed rather
                    // than silently spending credits or granting overage.
                    return Err(AiQuotaError::InsufficientAllowance {
                        requested: req.requested_units,
                        available: 0,
                    }
                    .into());
                }
                HostedAllowanceRouting::Unlimited => {
                    if let Some(remaining_cap) = hard_cap_remaining {
                        if req.requested_units > remaining_cap {
                            return Err(AiQuotaError::HardCapExceeded {
                                requested: req.requested_units,
                                remaining_cap,
                            }
                            .into());
                        }
                    }
                    Some(vec![AllocationWrite {
                        bucket_id: None,
                        kind: "included",
                        units: req.requested_units,
                        rate: 0,
                        charge: 0,
                    }])
                }
                HostedAllowanceRouting::Bucketed => {
            let bucket_rows = diesel::sql_query(
                "SELECT jsonb_build_object('id', id, 'kind', kind, \
                 'remaining_units', remaining_units) AS body \
                 FROM ai_credit_buckets \
                 WHERE subscription_id = $1 AND status = 'active' \
                   AND kind IN ('included', 'prepaid') \
                   AND (expires_at IS NULL OR expires_at > $2) \
                   AND (kind != 'included' OR period_start = $3) \
                 ORDER BY CASE kind WHEN 'included' THEN 0 ELSE 1 END, \
                   expires_at ASC NULLS LAST, created_at ASC, id ASC FOR UPDATE",
            )
            .bind::<SqlUuid, _>(subscription.id)
            .bind::<Timestamptz, _>(now)
            .bind::<Timestamptz, _>(subscription.period_start)
            .load::<JsonRow>(conn)?;
            let mut buckets = Vec::with_capacity(bucket_rows.len());
            for row in bucket_rows {
                buckets.push(decode_json::<BucketRow>(row.body, "credit_bucket")?);
            }
            let available_included: i64 = buckets
                .iter()
                .filter(|b| b.kind == "included")
                .fold(0i64, |total, b| total.saturating_add(b.remaining_units));
            let available_prepaid: i64 = buckets
                .iter()
                .filter(|b| b.kind == "prepaid")
                .fold(0i64, |total, b| total.saturating_add(b.remaining_units));
            let plan = allocate_reservation(
                available_included,
                available_prepaid,
                subscription.overage_consent,
                subscription.revision.overage_rate_micros_per_unit,
                hard_cap_remaining,
                req.requested_units,
            )?;

            let mut writes = Vec::new();
            let mut remaining_included = plan.included_units;
            let mut remaining_prepaid = plan.prepaid_units;
            for bucket in &buckets {
                if bucket.kind == "included" && remaining_included > 0 {
                    let take = remaining_included.min(bucket.remaining_units);
                    if take > 0 {
                        writes.push(AllocationWrite {
                            bucket_id: Some(bucket.id),
                            kind: "included",
                            units: take,
                            rate: 0,
                            charge: 0,
                        });
                        remaining_included -= take;
                    }
                } else if bucket.kind == "prepaid" && remaining_prepaid > 0 {
                    let take = remaining_prepaid.min(bucket.remaining_units);
                    if take > 0 {
                        writes.push(AllocationWrite {
                            bucket_id: Some(bucket.id),
                            kind: "prepaid",
                            units: take,
                            rate: 0,
                            charge: 0,
                        });
                        remaining_prepaid -= take;
                    }
                }
            }
            if plan.overage_units > 0 {
                writes.push(AllocationWrite {
                    bucket_id: None,
                    kind: "overage",
                    units: plan.overage_units,
                    rate: subscription
                        .revision
                        .overage_rate_micros_per_unit
                        .unwrap_or(0),
                    charge: plan.overage_charge_micros,
                });
            }
            Some(writes)
                }
            }
        } else {
            None
        };

        let revised_id = subscription.rate_revision_id;
        let billable_source_type = resolved.key_ownership.as_source_type().as_str();
        let rating_policy = json!({
            "offer_revision_id": revised_id,
            "billable_unit": subscription.revision.billable_unit.as_str(),
            "model_class": &subscription.revision.model_class,
            "ownership": billable_source_type,
            "late_usage": late_usage,
            "source_timestamp": &req.source_timestamp,
            "allocation_order": ["included", "prepaid", "overage"],
            "component": req.metric_component,
        });
        let ledger_id = Uuid::new_v4();
        let inserted: Option<Uuid> = diesel::sql_query(
            "INSERT INTO ai_usage_ledger \
             (id, operation_id, metric_component, customer_org_id, customer_branch_id, \
              seller_org_id, subscription_id, bot_id, model_id, model_class, offer_id, \
              offer_revision_id, billable_source_type, billable_source_id, source_timestamp, \
              reserved_units, accepted_units, state, rating_policy, period_start, period_end, \
              currency, overage_rate_micros_per_unit, platform_fee_micros_per_unit, \
              charge_micros, platform_fee_micros) \
             VALUES ($1,$2,$3,$4,$5,$6,$7,$8,$9,$10,$11,$12,$13,$14,$15,$16,NULL,'reserved',\
              $17,$18,$19,$20,$21,$22,0,0) \
             ON CONFLICT (operation_id, metric_component) DO NOTHING RETURNING id",
        )
        .bind::<SqlUuid, _>(ledger_id)
        .bind::<Text, _>(&req.operation_id)
        .bind::<Text, _>(&req.metric_component)
        .bind::<SqlUuid, _>(subscription.customer_org_id)
        .bind::<SqlUuid, _>(subscription.customer_branch_id)
        .bind::<SqlUuid, _>(subscription.seller_org_id)
        .bind::<Nullable<SqlUuid>, _>(Some(subscription.id))
        .bind::<SqlUuid, _>(req.bot_id)
        .bind::<Text, _>(&req.model_id)
        .bind::<Text, _>(&subscription.revision.model_class)
        .bind::<Nullable<SqlUuid>, _>(Some(subscription.offer_id))
        .bind::<Nullable<SqlUuid>, _>(Some(subscription.rate_revision_id))
        .bind::<Text, _>(billable_source_type)
        .bind::<Text, _>(&resolved.billable_source_id)
        .bind::<Timestamptz, _>(req.source_timestamp)
        .bind::<BigInt, _>(req.requested_units)
        .bind::<Jsonb, _>(&rating_policy)
        .bind::<Timestamptz, _>(subscription.period_start)
        .bind::<Timestamptz, _>(subscription.period_end)
        .bind::<Text, _>(&subscription.revision.currency)
        .bind::<BigInt, _>(
            subscription
                .revision
                .overage_rate_micros_per_unit
                .unwrap_or(0),
        )
        .bind::<BigInt, _>(subscription.revision.platform_fee_micros_per_unit)
        .get_result::<IdRow>(conn)
        .optional()?
        .map(|row| row.id);
        let Some(ledger_id) = inserted else {
            let existing = load_ledger_record(
                conn,
                &req.operation_id,
                &req.metric_component,
                true,
            )?
            .ok_or(AiSubscriptionError::Conflict)?;
            validate_existing_replay(&existing, &subscription, resolved, req)?;
            return replay_result(existing, true);
        };

        if let Some(writes) = allocation_plan {
            for (allocation_order, write) in writes.into_iter().enumerate() {
                if let Some(bucket_id) = write.bucket_id {
                    let updated = diesel::sql_query(
                        "UPDATE ai_credit_buckets \
                         SET remaining_units = remaining_units - $2, \
                             reserved_units = reserved_units + $2, updated_at = NOW() \
                         WHERE id = $1 AND remaining_units >= $2 AND status = 'active'",
                    )
                    .bind::<SqlUuid, _>(bucket_id)
                    .bind::<BigInt, _>(write.units)
                    .execute(conn)?;
                    if updated != 1 {
                        return Err(AiSubscriptionError::Conflict);
                    }
                }
                diesel::sql_query(
                    "INSERT INTO ai_usage_allocations \
                     (id, ledger_id, bucket_id, bucket_kind, reserved_units, accepted_units, \
                      rate_micros_per_unit, charge_micros, allocation_order) \
                     VALUES ($1,$2,$3,$4,$5,0,$6,$7,$8)",
                )
                .bind::<SqlUuid, _>(Uuid::new_v4())
                .bind::<SqlUuid, _>(ledger_id)
                .bind::<Nullable<SqlUuid>, _>(write.bucket_id)
                .bind::<Text, _>(write.kind)
                .bind::<BigInt, _>(write.units)
                .bind::<BigInt, _>(write.rate)
                .bind::<BigInt, _>(write.charge)
                .bind::<Int4, _>(allocation_order as i32)
                .execute(conn)?;
            }
        }
        let record = load_ledger_record(conn, &req.operation_id, &req.metric_component, false)?
            .ok_or(AiSubscriptionError::NotFound)?;
        replay_result(record, false)
    })
}
