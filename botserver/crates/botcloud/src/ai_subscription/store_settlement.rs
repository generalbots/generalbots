use crate::ai_subscription::errors::{AiAuthorizationError, AiSubscriptionError, AiQuotaError};
use crate::ai_subscription::store_common::{decode_json, open_conn, JsonRow};
use crate::ai_subscription::store_ledger::{
    load_ledger_record, validate_usage_key, LedgerRecord,
};
use crate::ai_subscription::types::{AiLedgerState, LedgerEntryView};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Text, Uuid as SqlUuid};
use serde::Deserialize;
use uuid::Uuid;

pub fn meter_for_component(metric_component: &str) -> &'static str {
    let lower = metric_component.to_ascii_lowercase();
    if lower.contains("input") {
        botbilling::meters::AI_INPUT_TOKENS_METER
    } else if lower.contains("output") {
        botbilling::meters::AI_OUTPUT_TOKENS_METER
    } else {
        botbilling::meters::AI_UNITS_METER
    }
}

#[derive(Deserialize)]
struct AllocationRow {
    id: Uuid,
    bucket_id: Option<Uuid>,
    bucket_kind: String,
    reserved_units: i64,
    rate_micros_per_unit: i64,
}

pub(crate) fn authorize_ledger_org(
    record: &LedgerRecord,
    authorized_org_id: Uuid,
) -> Result<(), AiSubscriptionError> {
    if authorized_org_id.is_nil()
        || (record.customer_org_id != authorized_org_id
            && record.seller_org_id != authorized_org_id)
    {
        return Err(AiAuthorizationError::Forbidden.into());
    }
    Ok(())
}

fn load_allocations(
    conn: &mut diesel::PgConnection,
    ledger_id: Uuid,
) -> Result<Vec<AllocationRow>, AiSubscriptionError> {
    let rows = diesel::sql_query(
        "SELECT jsonb_build_object(\
         'id', id, 'bucket_id', bucket_id, 'bucket_kind', bucket_kind, \
         'reserved_units', reserved_units, \
         'rate_micros_per_unit', rate_micros_per_unit) AS body \
         FROM ai_usage_allocations WHERE ledger_id = $1 \
         ORDER BY allocation_order ASC, id ASC FOR UPDATE",
    )
    .bind::<SqlUuid, _>(ledger_id)
    .load::<JsonRow>(conn)?;
    let mut allocations = Vec::with_capacity(rows.len());
    for row in rows {
        allocations.push(decode_json::<AllocationRow>(row.body, "usage_allocation")?);
    }
    Ok(allocations)
}

fn update_bucket_on_settlement(
    conn: &mut diesel::PgConnection,
    bucket_id: Uuid,
    allocation_id: Uuid,
    reserved: i64,
    consumed: i64,
    released: i64,
) -> Result<(), AiSubscriptionError> {
    let updated = diesel::sql_query(
        "UPDATE ai_credit_buckets \
         SET reserved_units = reserved_units - $2, \
             consumed_units = consumed_units + $3, \
             remaining_units = remaining_units + CASE WHEN status = 'active' THEN $4 ELSE 0 END, \
             total_units = total_units - CASE WHEN status = 'expired' THEN $4 ELSE 0 END, \
             updated_at = NOW() \
         WHERE id = $1 AND reserved_units >= $2 AND status IN ('active', 'expired')",
    )
    .bind::<SqlUuid, _>(bucket_id)
    .bind::<BigInt, _>(reserved)
    .bind::<BigInt, _>(consumed)
    .bind::<BigInt, _>(released)
    .execute(conn)?;
    if updated != 1 {
        return Err(AiSubscriptionError::Conflict);
    }
    // Rollover expires only unreserved units. A later release must expire
    // the unused part of this hold in the same transaction as settlement.
    if released > 0 {
        diesel::sql_query(
            "INSERT INTO ai_credit_adjustments \
             (bucket_id, subscription_id, customer_org_id, seller_org_id, kind, \
              units_delta, currency, reason, idempotency_key) \
             SELECT b.id, b.subscription_id, b.customer_org_id, b.seller_org_id, \
                    'expiry', $2, l.currency, 'credit_expiry', $3 \
             FROM ai_credit_buckets b \
             JOIN ai_usage_allocations a ON a.bucket_id = b.id \
             JOIN ai_usage_ledger l ON l.id = a.ledger_id \
             WHERE b.id = $1 AND b.status = 'expired' AND a.id = $4",
        )
        .bind::<SqlUuid, _>(bucket_id)
        .bind::<BigInt, _>(-released)
        .bind::<Text, _>(format!("expiry:allocation:{allocation_id}"))
        .bind::<SqlUuid, _>(allocation_id)
        .execute(conn)?;
    }
    Ok(())
}

fn persist_meter_event(
    conn: &mut diesel::PgConnection,
    record: &LedgerRecord,
    accepted_units: i64,
) -> Result<(), AiSubscriptionError> {
    if accepted_units <= 0 {
        return Ok(());
    }
    let event = botbilling::meters::PersistentMeterEvent {
        organization_id: record.customer_org_id,
        meter: meter_for_component(&record.metric_component).to_string(),
        amount: accepted_units,
        period_start: record.period_start,
        period_end: record.period_end,
    };
    botbilling::meters::record_persistent_meter(conn, &event).map_err(|error| {
        tracing::error!(error = %error, "AI persistent meter write failed");
        AiSubscriptionError::Storage("meter")
    })
}

pub fn settle_usage(
    pool: &botlib::db_pool::DbPool,
    operation_id: &str,
    metric_component: &str,
    accepted_units: Option<i64>,
    reviewed: bool,
    authorized_org_id: Uuid,
) -> Result<LedgerEntryView, AiSubscriptionError> {
    validate_usage_key(operation_id, metric_component)?;
    let mut conn = open_conn(pool)?;
    conn.build_transaction().run::<_, AiSubscriptionError, _>(|conn| {
        let record = load_ledger_record(conn, operation_id, metric_component, true)?
            .ok_or(AiSubscriptionError::NotFound)?;
        authorize_ledger_org(&record, authorized_org_id)?;
        let state = record.state()?;
        if matches!(
            state,
            AiLedgerState::Settled | AiLedgerState::Released | AiLedgerState::Cancelled
        ) {
            return record.view(true);
        }
        if state == AiLedgerState::PendingReview && !(reviewed && accepted_units.is_some()) {
            return record.view(true);
        }
        let Some(actual) = accepted_units else {
            if state == AiLedgerState::PendingReview {
                return record.view(true);
            }
            // Unknown final count: hold the reservation, never bill an estimate.
            diesel::sql_query(
                "UPDATE ai_usage_ledger SET state = 'pending_review', updated_at = NOW() \
                 WHERE id = $1",
            )
            .bind::<SqlUuid, _>(record.id)
            .execute(conn)?;
            let updated = load_ledger_record(conn, operation_id, metric_component, false)?
                .ok_or(AiSubscriptionError::NotFound)?;
            return updated.view(false);
        };
        if actual < 0 {
            return Err(AiQuotaError::InvalidAmount { requested: actual }.into());
        }
        if actual > record.reserved_units {
            return Err(AiQuotaError::ReservationExceeded {
                reserved: record.reserved_units,
                actual,
            }
            .into());
        }
        let allocations = load_allocations(conn, record.id)?;
        let mut remaining_actual = actual;
        let mut charge_micros: i64 = 0;
        for allocation in allocations {
            let consumed = remaining_actual.min(allocation.reserved_units);
            let released = allocation.reserved_units - consumed;
            remaining_actual -= consumed;
            let allocation_charge = if allocation.bucket_kind == "overage" {
                consumed
                    .checked_mul(allocation.rate_micros_per_unit)
                    .ok_or(AiSubscriptionError::Validation("overage charge overflow"))?
            } else {
                0
            };
            charge_micros = charge_micros
                .checked_add(allocation_charge)
                .ok_or(AiSubscriptionError::Validation("overage charge overflow"))?;
            if let Some(bucket_id) = allocation.bucket_id {
                update_bucket_on_settlement(
                    conn,
                    bucket_id,
                    allocation.id,
                    allocation.reserved_units,
                    consumed,
                    released,
                )?;
            }
            diesel::sql_query(
                "UPDATE ai_usage_allocations \
                 SET accepted_units = $2, charge_micros = $3 \
                 WHERE id = $1",
            )
            .bind::<SqlUuid, _>(allocation.id)
            .bind::<BigInt, _>(consumed)
            .bind::<BigInt, _>(allocation_charge)
            .execute(conn)?;
        }
        if remaining_actual > 0 && record.billable_source_type == "provider_paid" {
            return Err(AiQuotaError::ReservationExceeded {
                reserved: record.reserved_units,
                actual,
            }
            .into());
        }
        if record.billable_source_type != "provider_paid" {
            // BYOK and separately contracted platform fees never consume
            // hosted credits and therefore carry no overage charge.
            charge_micros = 0;
        }
        let platform_fee_micros = actual
            .checked_mul(record.platform_fee_micros_per_unit)
            .ok_or(AiSubscriptionError::Validation("platform fee overflow"))?;
        diesel::sql_query(
            "UPDATE ai_usage_ledger \
             SET accepted_units = $2, state = 'settled', charge_micros = $3, \
                 platform_fee_micros = $4, updated_at = NOW() \
             WHERE id = $1",
        )
        .bind::<SqlUuid, _>(record.id)
        .bind::<BigInt, _>(actual)
        .bind::<BigInt, _>(charge_micros)
        .bind::<BigInt, _>(platform_fee_micros)
        .execute(conn)?;
        persist_meter_event(conn, &record, actual)?;
        let updated = load_ledger_record(conn, operation_id, metric_component, false)?
            .ok_or(AiSubscriptionError::NotFound)?;
        updated.view(false)
    })
}

pub fn release_usage(
    pool: &botlib::db_pool::DbPool,
    operation_id: &str,
    metric_component: &str,
    authorized_org_id: Uuid,
) -> Result<LedgerEntryView, AiSubscriptionError> {
    validate_usage_key(operation_id, metric_component)?;
    let mut conn = open_conn(pool)?;
    conn.build_transaction().run::<_, AiSubscriptionError, _>(|conn| {
        let record = load_ledger_record(conn, operation_id, metric_component, true)?
            .ok_or(AiSubscriptionError::NotFound)?;
        authorize_ledger_org(&record, authorized_org_id)?;
        let state = record.state()?;
        if matches!(
            state,
            AiLedgerState::Released | AiLedgerState::Cancelled | AiLedgerState::Settled
        ) {
            return record.view(true);
        }
        if state == AiLedgerState::PendingReview {
            // Unknown usage stays pending review; it cannot be silently dropped.
            return Err(AiSubscriptionError::Conflict);
        }
        let allocations = load_allocations(conn, record.id)?;
        for allocation in allocations {
            if let Some(bucket_id) = allocation.bucket_id {
                update_bucket_on_settlement(
                    conn,
                    bucket_id,
                    allocation.id,
                    allocation.reserved_units,
                    0,
                    allocation.reserved_units,
                )?;
            }
            diesel::sql_query(
                "UPDATE ai_usage_allocations SET accepted_units = 0, charge_micros = 0 \
                 WHERE id = $1",
            )
            .bind::<SqlUuid, _>(allocation.id)
            .execute(conn)?;
        }
        diesel::sql_query(
            "UPDATE ai_usage_ledger \
             SET state = 'released', accepted_units = NULL, charge_micros = 0, \
                 platform_fee_micros = 0, updated_at = NOW() \
             WHERE id = $1",
        )
        .bind::<SqlUuid, _>(record.id)
        .execute(conn)?;
        let updated = load_ledger_record(conn, operation_id, metric_component, false)?
            .ok_or(AiSubscriptionError::NotFound)?;
        updated.view(false)
    })
}
