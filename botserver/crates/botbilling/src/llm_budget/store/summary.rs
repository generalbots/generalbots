//! Durable LLM usage summary for Settings and the Cloud dashboard.

use super::common::*;
use super::super::policy::{LlmAllowance, LlmBudgetError, LlmBudgetSnapshot};
use botlib::db_pool::DbPool;
use chrono::{NaiveDate, Utc};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Date, Uuid as SqlUuid};
use serde::Serialize;
use uuid::Uuid;

#[derive(Debug, Clone, Serialize)]
pub struct LlmBotUsage {
    pub bot_id: Uuid,
    pub tokens_day: u64,
    pub tokens_month: u64,
    pub cost_micros_month: u64,
}

#[derive(Debug, Clone, Serialize)]
pub struct LlmUsageSummary {
    pub org_id: Uuid,
    pub plan_id: String,
    pub day_start: NaiveDate,
    pub month_start: NaiveDate,
    pub tokens_used_day: u64,
    pub tokens_reserved_day: u64,
    pub tokens_used_month: u64,
    pub tokens_reserved_month: u64,
    pub spend_micros_used_day: u64,
    pub spend_micros_reserved_day: u64,
    pub spend_micros_used_month: u64,
    pub spend_micros_reserved_month: u64,
    pub tokens_limit_day: Option<u64>,
    pub tokens_limit_month: Option<u64>,
    pub spend_micros_limit_day: Option<u64>,
    pub spend_micros_limit_month: Option<u64>,
    pub per_bot: Vec<LlmBotUsage>,
}

#[derive(QueryableByName)]
struct BotUsageRow {
    #[diesel(sql_type = SqlUuid)]
    bot_id: Uuid,
    #[diesel(sql_type = BigInt)]
    tokens_day: i64,
    #[diesel(sql_type = BigInt)]
    tokens_month: i64,
    #[diesel(sql_type = BigInt)]
    cost_micros_month: i64,
}

/// Read the durable current-window summary for an organization (used by the
/// Cloud dashboard and Settings usage endpoint).
pub fn llm_usage_summary(
    pool: &DbPool,
    org_id: Uuid,
    branch_id: Uuid,
    requested_plan_id: Option<&str>,
) -> Result<LlmUsageSummary, LlmBudgetError> {
    if org_id.is_nil() {
        return Err(LlmBudgetError::Unavailable(
            "organization scope is missing".to_string(),
        ));
    }
    let mut conn = open_conn(pool)?;
    let (plan_id, allowance) = match requested_plan_id.map(str::trim).filter(|id| !id.is_empty()) {
        Some(requested) => {
            let normalized = crate::quotas::normalize_plan_id(Some(requested));
            if crate::partner_quota::is_partner_plan_key(Some(requested)) {
                let (resolved_plan, pinned_allowance) =
                    resolve_llm_budget(&mut conn, org_id, branch_id)?;
                if resolved_plan.as_str() != requested.trim() {
                    return Err(LlmBudgetError::Unavailable(format!(
                        "contract partner plan {resolved_plan} does not match requested plan {}",
                        requested.trim()
                    )));
                }
                (resolved_plan, pinned_allowance)
            } else {
                let (_, catalog) = LlmAllowance::for_plan(Some(&normalized));
                (normalized, catalog)
            }
        }
        None => resolve_llm_budget(&mut conn, org_id, branch_id)?,
    };
    let now = Utc::now();
    let (today, month_start) = window_dates(now);
    let account = load_account(&mut conn, org_id, false)?;
    let snapshot = match account {
        Some(mut account) => {
            account.rollover(today, month_start);
            account.snapshot()
        }
        None => LlmBudgetSnapshot::default(),
    };
    let rows = diesel::sql_query(
        "SELECT bot_id, \
           COALESCE(SUM(CASE WHEN state = 'settled' AND usage_day = $2 \
                                   THEN input_tokens + output_tokens \
                             WHEN state = 'reserved' AND usage_day = $2 \
                                   THEN reserved_tokens ELSE 0 END), 0)::bigint AS tokens_day, \
           COALESCE(SUM(CASE WHEN state = 'settled' \
                                   THEN input_tokens + output_tokens \
                             WHEN state = 'reserved' THEN reserved_tokens ELSE 0 END), 0)::bigint AS tokens_month, \
           COALESCE(SUM(CASE WHEN state = 'settled' THEN cost_micros ELSE 0 END), 0)::bigint AS cost_micros_month \
         FROM llm_budget_reservations \
         WHERE org_id = $1 AND usage_month = $3 AND state IN ('settled', 'reserved') \
         GROUP BY bot_id ORDER BY tokens_month DESC LIMIT 50",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<Date, _>(today)
    .bind::<Date, _>(month_start)
    .load::<BotUsageRow>(&mut conn)?;
    let per_bot = rows
        .into_iter()
        .map(|row| LlmBotUsage {
            bot_id: row.bot_id,
            tokens_day: to_u64(row.tokens_day),
            tokens_month: to_u64(row.tokens_month),
            cost_micros_month: to_u64(row.cost_micros_month),
        })
        .collect();
    Ok(LlmUsageSummary {
        org_id,
        plan_id,
        day_start: today,
        month_start,
        tokens_used_day: snapshot.tokens_used_day,
        tokens_reserved_day: snapshot.tokens_reserved_day,
        tokens_used_month: snapshot.tokens_used_month,
        tokens_reserved_month: snapshot.tokens_reserved_month,
        spend_micros_used_day: snapshot.spend_micros_used_day,
        spend_micros_reserved_day: snapshot.spend_micros_reserved_day,
        spend_micros_used_month: snapshot.spend_micros_used_month,
        spend_micros_reserved_month: snapshot.spend_micros_reserved_month,
        tokens_limit_day: allowance.tokens_per_day.value(),
        tokens_limit_month: allowance.tokens_per_month.value(),
        spend_micros_limit_day: allowance.spend_micros_per_day.value(),
        spend_micros_limit_month: allowance.spend_micros_per_month.value(),
        per_bot,
    })
}

/// Read durable per-org counters by plan id (used when only a user's default
/// organization is known for Settings).
pub fn llm_usage_summary_for_org(
    pool: &DbPool,
    org_id: Uuid,
    plan_id: Option<&str>,
) -> Result<LlmUsageSummary, LlmBudgetError> {
    #[derive(QueryableByName)]
    struct BranchOnlyRow {
        #[diesel(sql_type = SqlUuid)]
        branch_id: Uuid,
    }
    let mut conn = open_conn(pool)?;
    let branch_id = diesel::sql_query(
        "SELECT id AS branch_id FROM branches WHERE org_id = $1 ORDER BY created_at ASC LIMIT 1",
    )
    .bind::<SqlUuid, _>(org_id)
    .get_result::<BranchOnlyRow>(&mut conn)
    .optional()?
    .map(|row| row.branch_id)
    .unwrap_or(Uuid::nil());
    drop(conn);
    llm_usage_summary(pool, org_id, branch_id, plan_id)
}
