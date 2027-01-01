//! Settlement, release and runaway-spend alerts for LLM reservations.

use super::common::*;
use super::super::policy::{
    llm_alert_severity, LlmAllowance, LlmBudgetError, MAX_LLM_UNITS,
};
use botlib::db_pool::DbPool;
use chrono::{Duration, Utc};
use diesel::connection::Connection;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Text, Uuid as SqlUuid};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct LlmSettlement {
    pub input_tokens: u64,
    pub output_tokens: u64,
    pub total_tokens: u64,
    pub cost_micros: u64,
}

fn meter_settlement(
    conn: &mut PgConnection,
    org_id: Uuid,
    input_tokens: u64,
    output_tokens: u64,
) -> Result<(), LlmBudgetError> {
    let now = Utc::now();
    let day = now.date_naive();
    let start = day
        .and_hms_opt(0, 0, 0)
        .map(|naive| naive.and_utc())
        .unwrap_or(now);
    let end = start + Duration::days(1);
    for (meter, amount) in [
        (crate::meters::AI_INPUT_TOKENS_METER, input_tokens),
        (crate::meters::AI_OUTPUT_TOKENS_METER, output_tokens),
    ] {
        if amount == 0 {
            continue;
        }
        let event = crate::meters::PersistentMeterEvent {
            organization_id: org_id,
            meter: meter.to_string(),
            amount: to_i64(amount.min(MAX_LLM_UNITS)),
            period_start: start,
            period_end: end,
        };
        crate::meters::record_persistent_meter(conn, &event)
            .map_err(|error| LlmBudgetError::Unavailable(error.to_string()))?;
    }
    Ok(())
}

fn emit_budget_alert(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    bot_id: Uuid,
    plan_id: &str,
    metric: &str,
    used: u64,
    limit: u64,
    window: &str,
) {
    let Some(severity) = llm_alert_severity(used, limit) else {
        return;
    };
    let percentage = if limit == 0 {
        0.0
    } else {
        (used as f64 / limit as f64) * 100.0
    };
    let message = format!(
        "LLM {metric} {window} usage reached {used} of {limit} for plan {plan_id}"
    );
    let outcome = diesel::sql_query(
        "INSERT INTO billing_usage_alerts \
         (id, org_id, bot_id, branch_id, metric, severity, current_usage, usage_limit, \
          percentage, threshold, message, notification_channels, created_at, updated_at) \
         VALUES (gen_random_uuid(), $1, $2, $3, $4, $5, $6, $7, \
                 ($8::double precision)::numeric, 80, $9, '[\"in_app\"]'::jsonb, NOW(), NOW())",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(bot_id)
    .bind::<SqlUuid, _>(branch_id)
    .bind::<Text, _>(metric)
    .bind::<Text, _>(severity)
    .bind::<BigInt, _>(to_i64(used))
    .bind::<BigInt, _>(to_i64(limit))
    .bind::<diesel::sql_types::Float8, _>(percentage)
    .bind::<Text, _>(&message)
    .execute(conn);
    if let Err(error) = outcome {
        tracing::warn!("LLM budget alert persistence failed: {error}");
    }
}

fn maybe_alert(
    conn: &mut PgConnection,
    reservation: &ReservationRow,
    account: &AccountRow,
    allowance: &LlmAllowance,
) {
    for (metric, used, limit) in [
        (
            "llm_tokens",
            to_u64(account.tokens_used_day),
            allowance.tokens_per_day.value().unwrap_or(0),
        ),
        (
            "llm_tokens",
            to_u64(account.tokens_used_month),
            allowance.tokens_per_month.value().unwrap_or(0),
        ),
        (
            "llm_spend_micros",
            to_u64(account.spend_micros_used_day),
            allowance.spend_micros_per_day.value().unwrap_or(0),
        ),
        (
            "llm_spend_micros",
            to_u64(account.spend_micros_used_month),
            allowance.spend_micros_per_month.value().unwrap_or(0),
        ),
    ] {
        if limit > 0 {
            emit_budget_alert(
                conn,
                reservation.org_id,
                reservation.branch_id,
                reservation.bot_id,
                &reservation.plan_id,
                metric,
                used,
                limit,
                "window",
            );
        }
    }
}

/// Settle a reserved platform turn with real provider token/cost usage.
pub fn settle_llm_turn(
    pool: &DbPool,
    operation_id: &str,
    input_tokens: u64,
    output_tokens: u64,
    cost_micros: u64,
    estimated_cost: bool,
) -> Result<LlmSettlement, LlmBudgetError> {
    validate_operation_id(operation_id)?;
    let total_tokens = input_tokens
        .saturating_add(output_tokens)
        .min(MAX_LLM_UNITS);
    let cost_micros = cost_micros.min(MAX_LLM_UNITS);
    let mut conn = open_conn(pool)?;
    conn.build_transaction().run::<_, LlmBudgetError, _>(|conn| {
        let reservation = load_reservation(conn, operation_id, true)?
            .ok_or(LlmBudgetError::NotFound)?;
        if reservation.state == "settled" {
            return Ok(LlmSettlement {
                input_tokens: to_u64(reservation.input_tokens),
                output_tokens: to_u64(reservation.output_tokens),
                total_tokens: to_u64(reservation.input_tokens)
                    .saturating_add(to_u64(reservation.output_tokens)),
                cost_micros: to_u64(reservation.cost_micros),
            });
        }
        if reservation.state != "reserved" {
            return Err(LlmBudgetError::Conflict);
        }
        if reservation.billable_source == "platform" {
            let now = Utc::now();
            let (today, month_start) = window_dates(now);
            let account = load_account(conn, reservation.org_id, true)?;
            if let Some(mut account) = account {
                account.rollover(today, month_start);
                let mut snapshot = account.snapshot();
                let reserved_tokens = to_u64(reservation.reserved_tokens);
                let reserved_micros = to_u64(reservation.reserved_micros);
                if reservation.usage_day == today && reservation.usage_month == month_start {
                    snapshot.settle(
                        reserved_tokens,
                        reserved_micros,
                        total_tokens,
                        cost_micros,
                    );
                    account.apply_snapshot(snapshot);
                } else if reservation.usage_month == month_start {
                    snapshot.tokens_reserved_month = snapshot
                        .tokens_reserved_month
                        .saturating_sub(reserved_tokens);
                    snapshot.spend_micros_reserved_month = snapshot
                        .spend_micros_reserved_month
                        .saturating_sub(reserved_micros);
                    snapshot.tokens_used_month = snapshot
                        .tokens_used_month
                        .saturating_add(total_tokens);
                    snapshot.spend_micros_used_month = snapshot
                        .spend_micros_used_month
                        .saturating_add(cost_micros);
                    account.apply_snapshot(snapshot);
                }
                let (plan_id, allowance) =
                    resolve_llm_budget(conn, reservation.org_id, reservation.branch_id)?;
                account.plan_id = plan_id;
                account.persist(conn, &allowance)?;
                maybe_alert(conn, &reservation, &account, &allowance);
            }
            meter_settlement(conn, reservation.org_id, input_tokens, output_tokens)?;
        }
        diesel::sql_query(
            "UPDATE llm_budget_reservations \
             SET state = 'settled', input_tokens = $2, output_tokens = $3, \
                 cost_micros = $4, estimated_cost = $5, settled_at = NOW() \
             WHERE operation_id = $1",
        )
        .bind::<Text, _>(operation_id)
        .bind::<BigInt, _>(to_i64(input_tokens))
        .bind::<BigInt, _>(to_i64(output_tokens))
        .bind::<BigInt, _>(to_i64(cost_micros))
        .bind::<diesel::sql_types::Bool, _>(estimated_cost)
        .execute(conn)?;
        Ok(LlmSettlement {
            input_tokens,
            output_tokens,
            total_tokens,
            cost_micros,
        })
    })
}

/// Release a reservation when the provider call fails, is stopped, or is
/// refused before producing a settled answer.
pub fn release_llm_turn(pool: &DbPool, operation_id: &str) -> Result<(), LlmBudgetError> {
    validate_operation_id(operation_id)?;
    let mut conn = open_conn(pool)?;
    conn.build_transaction().run::<_, LlmBudgetError, _>(|conn| {
        let Some(reservation) = load_reservation(conn, operation_id, true)? else {
            return Ok(());
        };
        if reservation.state == "settled" || reservation.state == "released" {
            return Ok(());
        }
        if reservation.billable_source == "platform" {
            let now = Utc::now();
            let (today, month_start) = window_dates(now);
            if let Some(mut account) = load_account(conn, reservation.org_id, true)? {
                account.rollover(today, month_start);
                let mut snapshot = account.snapshot();
                if reservation.usage_day == today && reservation.usage_month == month_start {
                    snapshot.release(
                        to_u64(reservation.reserved_tokens),
                        to_u64(reservation.reserved_micros),
                    );
                } else if reservation.usage_month == month_start {
                    snapshot.tokens_reserved_month = snapshot
                        .tokens_reserved_month
                        .saturating_sub(to_u64(reservation.reserved_tokens));
                    snapshot.spend_micros_reserved_month = snapshot
                        .spend_micros_reserved_month
                        .saturating_sub(to_u64(reservation.reserved_micros));
                }
                account.apply_snapshot(snapshot);
                let (plan_id, allowance) =
                    resolve_llm_budget(conn, reservation.org_id, reservation.branch_id)?;
                account.plan_id = plan_id;
                account.persist(conn, &allowance)?;
            }
        }
        diesel::sql_query(
            "UPDATE llm_budget_reservations \
             SET state = 'released', settled_at = NOW() WHERE operation_id = $1",
        )
        .bind::<Text, _>(operation_id)
        .execute(conn)?;
        Ok(())
    })
}
