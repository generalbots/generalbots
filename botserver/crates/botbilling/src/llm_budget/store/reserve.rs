//! LLM budget reservations for platform-funded and BYOK/subscription turns.

use super::common::*;
use super::super::policy::{LlmAllowance, LlmBillingMode, LlmBudgetError, MAX_LLM_UNITS};
use botlib::db_pool::DbPool;
use chrono::Utc;
use diesel::connection::Connection;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Date, Text, Uuid as SqlUuid};
use uuid::Uuid;

pub fn reserve_llm_turn(
    pool: &DbPool,
    bot_id: Uuid,
    operation_id: &str,
    model: &str,
    provider: &str,
    estimated_tokens: u64,
    estimated_micros: u64,
) -> Result<LlmReservation, LlmBudgetError> {
    validate_operation_id(operation_id)?;
    let estimated_tokens = estimated_tokens.min(MAX_LLM_UNITS);
    let estimated_micros = estimated_micros.min(MAX_LLM_UNITS);
    let mut conn = open_conn(pool)?;
    conn.build_transaction().run::<_, LlmBudgetError, _>(|conn| {
        if let Some(existing) = load_reservation(conn, operation_id, true)? {
            if existing.state == "released" {
                return Err(LlmBudgetError::Conflict);
            }
            return Ok(existing.into_reservation());
        }
        let (org_id, branch_id) = load_bot_scope(conn, bot_id)?;
        let plan_id = resolve_org_plan(conn, org_id, branch_id)?;
        let (_, allowance) = LlmAllowance::for_plan(Some(&plan_id));
        let now = Utc::now();
        let (today, month_start) = window_dates(now);
        let mut account = ensure_account(conn, org_id, &plan_id, today, month_start)?;
        account.plan_id = plan_id.clone();
        account.rollover(today, month_start);
        let mut snapshot = account.snapshot();
        snapshot.reserve(&allowance, &plan_id, estimated_tokens, estimated_micros)?;
        account.apply_snapshot(snapshot);
        account.persist(conn, &allowance)?;
        diesel::sql_query(
            "INSERT INTO llm_budget_reservations \
             (operation_id, org_id, branch_id, bot_id, plan_id, billable_source, model, provider, \
              reserved_tokens, reserved_micros, state, usage_day, usage_month) \
             VALUES ($1, $2, $3, $4, $5, 'platform', $6, $7, $8, $9, 'reserved', $10, $11)",
        )
        .bind::<Text, _>(operation_id)
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<SqlUuid, _>(bot_id)
        .bind::<Text, _>(&plan_id)
        .bind::<Text, _>(model)
        .bind::<Text, _>(provider)
        .bind::<BigInt, _>(to_i64(estimated_tokens))
        .bind::<BigInt, _>(to_i64(estimated_micros))
        .bind::<Date, _>(today)
        .bind::<Date, _>(month_start)
        .execute(conn)?;
        Ok(LlmReservation {
            operation_id: operation_id.to_string(),
            org_id,
            branch_id,
            bot_id,
            plan_id,
            billable_source: "platform".to_string(),
            reserved_tokens: estimated_tokens,
            reserved_micros: estimated_micros,
        })
    })
}


pub fn record_non_platform_llm_turn(
    pool: &DbPool,
    bot_id: Uuid,
    operation_id: &str,
    model: &str,
    provider: &str,
    mode: LlmBillingMode,
    input_tokens: u64,
    output_tokens: u64,
    cost_micros: u64,
    estimated_cost: bool,
) -> Result<(), LlmBudgetError> {
    validate_operation_id(operation_id)?;
    if mode.consumes_platform_allowance() {
        return Err(LlmBudgetError::Unavailable(
            "record_non_platform_llm_turn requires a BYOK or subscription mode".to_string(),
        ));
    }
    let total_tokens = input_tokens
        .saturating_add(output_tokens)
        .min(MAX_LLM_UNITS);
    let mut conn = open_conn(pool)?;
    conn.build_transaction().run::<(), LlmBudgetError, _>(|conn| {
        let (org_id, branch_id) = load_bot_scope(conn, bot_id)?;
        let plan_id = resolve_org_plan(conn, org_id, branch_id)?;
        let now = Utc::now();
        let (today, month_start) = window_dates(now);
        diesel::sql_query(
            "INSERT INTO llm_budget_reservations \
             (operation_id, org_id, branch_id, bot_id, plan_id, billable_source, model, provider, \
              reserved_tokens, reserved_micros, input_tokens, output_tokens, cost_micros, \
              state, estimated_cost, usage_day, usage_month, settled_at) \
             VALUES ($1, $2, $3, $4, $5, $6, $7, $8, $9, $10, $11, $12, $13, \
                     'settled', $14, $15, $16, NOW()) \
             ON CONFLICT (operation_id) DO NOTHING",
        )
        .bind::<Text, _>(operation_id)
        .bind::<SqlUuid, _>(org_id)
        .bind::<SqlUuid, _>(branch_id)
        .bind::<SqlUuid, _>(bot_id)
        .bind::<Text, _>(&plan_id)
        .bind::<Text, _>(mode.as_str())
        .bind::<Text, _>(model)
        .bind::<Text, _>(provider)
        .bind::<BigInt, _>(to_i64(total_tokens))
        .bind::<BigInt, _>(to_i64(cost_micros))
        .bind::<BigInt, _>(to_i64(input_tokens))
        .bind::<BigInt, _>(to_i64(output_tokens))
        .bind::<BigInt, _>(to_i64(cost_micros))
        .bind::<diesel::sql_types::Bool, _>(estimated_cost)
        .bind::<Date, _>(today)
        .bind::<Date, _>(month_start)
        .execute(conn)?;
        Ok::<(), LlmBudgetError>(())
    })
}

