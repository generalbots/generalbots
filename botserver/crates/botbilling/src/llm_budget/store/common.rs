//! Durable PostgreSQL ledger for platform-funded LLM usage.
//!
//! One `llm_budget_accounts` row per organization is locked with `FOR UPDATE`
//! for every reservation/settlement/release, which serializes concurrent turns
//! across replicas. `llm_budget_reservations` records each operation with its
//! bot, plan, source, model, day/month and real token/cost settlement so usage
//! survives restarts and can be summarized per org/bot/day/month.

use super::super::policy::{LlmAllowance, LlmBudgetError, LlmBudgetSnapshot};
use botlib::db_pool::DbPool;
use chrono::{Datelike, NaiveDate, Utc};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Date, Nullable, Text, Uuid as SqlUuid};
use uuid::Uuid;

pub(super) fn to_i64(value: u64) -> i64 {
    value.min(i64::MAX as u64) as i64
}

pub(super) fn to_u64(value: i64) -> u64 {
    value.max(0) as u64
}

pub(super) fn window_dates(now: chrono::DateTime<Utc>) -> (NaiveDate, NaiveDate) {
    let day = now.date_naive();
    let month = NaiveDate::from_ymd_opt(day.year(), day.month(), 1).unwrap_or(day);
    (day, month)
}

pub(super) fn open_conn(
    pool: &DbPool,
) -> Result<
    diesel::r2d2::PooledConnection<diesel::r2d2::ConnectionManager<diesel::PgConnection>>,
    LlmBudgetError,
> {
    pool.get()
        .map_err(|error| LlmBudgetError::Unavailable(format!("db pool: {error}")))
}

#[derive(QueryableByName)]
struct BotScopeRow {
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    branch_id: Uuid,
}

pub(super) fn load_bot_scope(conn: &mut PgConnection, bot_id: Uuid) -> Result<(Uuid, Uuid), LlmBudgetError> {
    if bot_id.is_nil() {
        return Err(LlmBudgetError::Unavailable(
            "bot has no tenant organization; platform LLM budget is unknown (fail closed)"
                .to_string(),
        ));
    }
    let row = diesel::sql_query(
        "SELECT b.org_id AS org_id, b.branch_id AS branch_id \
         FROM bots b WHERE b.id = $1 LIMIT 1",
    )
    .bind::<SqlUuid, _>(bot_id)
    .get_result::<BotScopeRow>(conn)
    .optional()?
    .ok_or_else(|| {
        LlmBudgetError::Unavailable(
            "bot tenant scope is missing; platform LLM budget is unknown (fail closed)".to_string(),
        )
    })?;
    if row.org_id.is_nil() || row.branch_id.is_nil() {
        return Err(LlmBudgetError::Unavailable(
            "bot tenant scope is incomplete; platform LLM budget is unknown (fail closed)"
                .to_string(),
        ));
    }
    Ok((row.org_id, row.branch_id))
}

#[derive(QueryableByName)]
struct PlanRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    plan_key: Option<String>,
}

/// Resolve the effective plan id and LLM allowance for an organization/branch.
///
/// A contract with a pinned partner offer-revision snapshot uses the immutable
/// pinned policy (bounded by its approved ceiling tier) rather than the
/// platform catalog. Missing contracts fall back to Free; unknown, tampered or
/// unpinned partner contracts fail closed.
pub(super) fn resolve_llm_budget(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<(String, LlmAllowance), LlmBudgetError> {
    let row = diesel::sql_query(
        "SELECT br.id AS id, br.plan_key AS plan_key \
         FROM billing_recurring br \
         LEFT JOIN branches b ON b.id = br.branch_id \
         WHERE br.status IN ('active', 'trialing') \
           AND (br.org_id = $1 OR b.org_id = $1) \
         ORDER BY CASE WHEN br.branch_id = $2 THEN 0 WHEN br.branch_id IS NULL THEN 1 ELSE 2 END, \
                  br.created_at DESC \
         LIMIT 1",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<SqlUuid, _>(branch_id)
    .get_result::<PlanRow>(conn)
    .optional()?;
    let Some(row) = row else {
        // Missing contract fails closed to Free.
        return Ok(LlmAllowance::for_plan(Some("free")));
    };
    let input = crate::partner_quota::ContractResolutionInput {
        contract_id: row.id,
        plan_key: row.plan_key.clone(),
        org_id,
        // Verify the pin against the caller's branch; a branch-neighbor
        // contract must not leak a branch-specific partner policy.
        branch_id: Some(branch_id),
    };
    let partner = crate::partner_quota::resolve_partner_contract_with_conn(conn, &input)
        .map_err(|error| LlmBudgetError::Unavailable(error.to_string()))?;
    if let Some(pin) = partner {
        return Ok((pin.plan_id.clone(), pin.llm_allowance()));
    }
    let plan_id = crate::entitlements::resolve_plan_key_for_contract(
        row.plan_key.as_deref(),
        None,
        0,
    )
    .map_err(|error| LlmBudgetError::Unavailable(error.to_string()))?;
    Ok(LlmAllowance::for_plan(Some(&plan_id)))
}

/// Kept for callers that only need the plan identity.
pub(super) fn resolve_org_plan(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<String, LlmBudgetError> {
    resolve_llm_budget(conn, org_id, branch_id).map(|(plan_id, _)| plan_id)
}

#[derive(Debug, Clone, QueryableByName)]
pub(super) struct AccountRow {
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
    #[diesel(sql_type = Text)]
    pub(super) plan_id: String,
    #[diesel(sql_type = Date)]
    day_start: NaiveDate,
    #[diesel(sql_type = Date)]
    month_start: NaiveDate,
    #[diesel(sql_type = BigInt)]
    pub(super) tokens_used_day: i64,
    #[diesel(sql_type = BigInt)]
    tokens_reserved_day: i64,
    #[diesel(sql_type = BigInt)]
    pub(super) tokens_used_month: i64,
    #[diesel(sql_type = BigInt)]
    tokens_reserved_month: i64,
    #[diesel(sql_type = BigInt)]
    pub(super) spend_micros_used_day: i64,
    #[diesel(sql_type = BigInt)]
    spend_micros_reserved_day: i64,
    #[diesel(sql_type = BigInt)]
    pub(super) spend_micros_used_month: i64,
    #[diesel(sql_type = BigInt)]
    spend_micros_reserved_month: i64,
}

impl AccountRow {
    pub(super) fn snapshot(&self) -> LlmBudgetSnapshot {
        LlmBudgetSnapshot {
            tokens_used_day: to_u64(self.tokens_used_day),
            tokens_reserved_day: to_u64(self.tokens_reserved_day),
            tokens_used_month: to_u64(self.tokens_used_month),
            tokens_reserved_month: to_u64(self.tokens_reserved_month),
            spend_micros_used_day: to_u64(self.spend_micros_used_day),
            spend_micros_reserved_day: to_u64(self.spend_micros_reserved_day),
            spend_micros_used_month: to_u64(self.spend_micros_used_month),
            spend_micros_reserved_month: to_u64(self.spend_micros_reserved_month),
        }
    }

    pub(super) fn apply_snapshot(&mut self, snapshot: LlmBudgetSnapshot) {
        self.tokens_used_day = to_i64(snapshot.tokens_used_day);
        self.tokens_reserved_day = to_i64(snapshot.tokens_reserved_day);
        self.tokens_used_month = to_i64(snapshot.tokens_used_month);
        self.tokens_reserved_month = to_i64(snapshot.tokens_reserved_month);
        self.spend_micros_used_day = to_i64(snapshot.spend_micros_used_day);
        self.spend_micros_reserved_day = to_i64(snapshot.spend_micros_reserved_day);
        self.spend_micros_used_month = to_i64(snapshot.spend_micros_used_month);
        self.spend_micros_reserved_month = to_i64(snapshot.spend_micros_reserved_month);
    }

    pub(super) fn rollover(&mut self, today: NaiveDate, month_start: NaiveDate) {
        if self.day_start != today {
            self.day_start = today;
            self.tokens_used_day = 0;
            self.tokens_reserved_day = 0;
            self.spend_micros_used_day = 0;
            self.spend_micros_reserved_day = 0;
        }
        if self.month_start != month_start {
            self.month_start = month_start;
            self.tokens_used_month = 0;
            self.tokens_reserved_month = 0;
            self.spend_micros_used_month = 0;
            self.spend_micros_reserved_month = 0;
        }
    }

    pub(super) fn limits(allowance: &LlmAllowance) -> (Option<i64>, Option<i64>, Option<i64>, Option<i64>) {
        (
            allowance.tokens_per_day.value().map(to_i64),
            allowance.tokens_per_month.value().map(to_i64),
            allowance.spend_micros_per_day.value().map(to_i64),
            allowance.spend_micros_per_month.value().map(to_i64),
        )
    }

    pub(super) fn persist(
        &self,
        conn: &mut PgConnection,
        allowance: &LlmAllowance,
    ) -> Result<(), LlmBudgetError> {
        let (token_day, token_month, spend_day, spend_month) = Self::limits(allowance);
        diesel::sql_query(
            "UPDATE llm_budget_accounts SET plan_id = $2, day_start = $3, month_start = $4, \
             tokens_used_day = $5, tokens_reserved_day = $6, \
             tokens_used_month = $7, tokens_reserved_month = $8, \
             spend_micros_used_day = $9, spend_micros_reserved_day = $10, \
             spend_micros_used_month = $11, spend_micros_reserved_month = $12, \
             tokens_limit_day = $13, tokens_limit_month = $14, \
             spend_micros_limit_day = $15, spend_micros_limit_month = $16, updated_at = NOW() \
             WHERE org_id = $1",
        )
        .bind::<SqlUuid, _>(self.org_id)
        .bind::<Text, _>(&self.plan_id)
        .bind::<Date, _>(self.day_start)
        .bind::<Date, _>(self.month_start)
        .bind::<BigInt, _>(self.tokens_used_day)
        .bind::<BigInt, _>(self.tokens_reserved_day)
        .bind::<BigInt, _>(self.tokens_used_month)
        .bind::<BigInt, _>(self.tokens_reserved_month)
        .bind::<BigInt, _>(self.spend_micros_used_day)
        .bind::<BigInt, _>(self.spend_micros_reserved_day)
        .bind::<BigInt, _>(self.spend_micros_used_month)
        .bind::<BigInt, _>(self.spend_micros_reserved_month)
        .bind::<Nullable<BigInt>, _>(token_day)
        .bind::<Nullable<BigInt>, _>(token_month)
        .bind::<Nullable<BigInt>, _>(spend_day)
        .bind::<Nullable<BigInt>, _>(spend_month)
        .execute(conn)?;
        Ok(())
    }
}

pub(super) fn load_account(
    conn: &mut PgConnection,
    org_id: Uuid,
    for_update: bool,
) -> Result<Option<AccountRow>, LlmBudgetError> {
    let lock = if for_update { " FOR UPDATE" } else { "" };
    let sql = format!(
        "SELECT org_id, plan_id, day_start, month_start, \
         tokens_used_day, tokens_reserved_day, tokens_used_month, tokens_reserved_month, \
         spend_micros_used_day, spend_micros_reserved_day, \
         spend_micros_used_month, spend_micros_reserved_month \
         FROM llm_budget_accounts WHERE org_id = $1{lock}"
    );
    Ok(diesel::sql_query(&sql)
        .bind::<SqlUuid, _>(org_id)
        .get_result::<AccountRow>(conn)
        .optional()?)
}

pub(super) fn ensure_account(
    conn: &mut PgConnection,
    org_id: Uuid,
    plan_id: &str,
    allowance: &LlmAllowance,
    today: NaiveDate,
    month_start: NaiveDate,
) -> Result<AccountRow, LlmBudgetError> {
    let (token_day, token_month, spend_day, spend_month) = AccountRow::limits(allowance);
    diesel::sql_query(
        "INSERT INTO llm_budget_accounts \
         (org_id, plan_id, day_start, month_start, tokens_limit_day, tokens_limit_month, \
          spend_micros_limit_day, spend_micros_limit_month) \
         VALUES ($1, $2, $3, $4, $5, $6, $7, $8) \
         ON CONFLICT (org_id) DO NOTHING",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<Text, _>(plan_id)
    .bind::<Date, _>(today)
    .bind::<Date, _>(month_start)
    .bind::<Nullable<BigInt>, _>(token_day)
    .bind::<Nullable<BigInt>, _>(token_month)
    .bind::<Nullable<BigInt>, _>(spend_day)
    .bind::<Nullable<BigInt>, _>(spend_month)
    .execute(conn)?;
    load_account(conn, org_id, true)?
        .ok_or_else(|| LlmBudgetError::Unavailable("LLM budget account row is missing".to_string()))
}

#[derive(Debug, Clone)]
pub struct LlmReservation {
    pub operation_id: String,
    pub org_id: Uuid,
    pub branch_id: Uuid,
    pub bot_id: Uuid,
    pub plan_id: String,
    pub billable_source: String,
    pub reserved_tokens: u64,
    pub reserved_micros: u64,
}

#[derive(Debug, Clone, QueryableByName)]
pub(super) struct ReservationRow {
    #[diesel(sql_type = Text)]
    pub(super) operation_id: String,
    #[diesel(sql_type = SqlUuid)]
    pub(super) org_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub(super) branch_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    pub(super) bot_id: Uuid,
    #[diesel(sql_type = Text)]
    pub(super) plan_id: String,
    #[diesel(sql_type = Text)]
    pub(super) billable_source: String,
    #[diesel(sql_type = BigInt)]
    pub(super) reserved_tokens: i64,
    #[diesel(sql_type = BigInt)]
    pub(super) reserved_micros: i64,
    #[diesel(sql_type = BigInt)]
    pub(super) input_tokens: i64,
    #[diesel(sql_type = BigInt)]
    pub(super) output_tokens: i64,
    #[diesel(sql_type = BigInt)]
    pub(super) cost_micros: i64,
    #[diesel(sql_type = Text)]
    pub(super) state: String,
    #[diesel(sql_type = Date)]
    pub(super) usage_day: NaiveDate,
    #[diesel(sql_type = Date)]
    pub(super) usage_month: NaiveDate,
}

impl ReservationRow {
    pub(super) fn into_reservation(self) -> LlmReservation {
        LlmReservation {
            operation_id: self.operation_id,
            org_id: self.org_id,
            branch_id: self.branch_id,
            bot_id: self.bot_id,
            plan_id: self.plan_id,
            billable_source: self.billable_source,
            reserved_tokens: to_u64(self.reserved_tokens),
            reserved_micros: to_u64(self.reserved_micros),
        }
    }
}

pub(super) fn load_reservation(
    conn: &mut PgConnection,
    operation_id: &str,
    for_update: bool,
) -> Result<Option<ReservationRow>, LlmBudgetError> {
    let lock = if for_update { " FOR UPDATE" } else { "" };
    let sql = format!(
        "SELECT operation_id, org_id, branch_id, bot_id, plan_id, billable_source, \
         reserved_tokens, reserved_micros, input_tokens, output_tokens, cost_micros, \
         state, usage_day, usage_month \
         FROM llm_budget_reservations WHERE operation_id = $1{lock}"
    );
    Ok(diesel::sql_query(&sql)
        .bind::<Text, _>(operation_id)
        .get_result::<ReservationRow>(conn)
        .optional()?)
}

pub(super) fn validate_operation_id(operation_id: &str) -> Result<(), LlmBudgetError> {
    if operation_id.trim().is_empty() || operation_id.len() > 128 {
        return Err(LlmBudgetError::Unavailable(
            "operation_id must be 1..=128 characters".to_string(),
        ));
    }
    Ok(())
}
