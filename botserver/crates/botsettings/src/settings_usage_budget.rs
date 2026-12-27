//! Durable LLM allowance/usage fragment for the Settings usage endpoint (#4647).

use diesel::prelude::*;
use serde_json::json;
use uuid::Uuid;

#[derive(diesel::QueryableByName)]
struct UserOrgRow {
    #[diesel(sql_type = diesel::sql_types::Uuid)]
    org_id: Uuid,
}

#[derive(diesel::QueryableByName)]
struct LlmBudgetRow {
    #[diesel(sql_type = diesel::sql_types::Text)]
    plan_id: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    day_start: String,
    #[diesel(sql_type = diesel::sql_types::Text)]
    month_start: String,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    tokens_used_day: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    tokens_reserved_day: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    tokens_used_month: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    tokens_reserved_month: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    spend_micros_used_day: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    spend_micros_reserved_day: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    spend_micros_used_month: i64,
    #[diesel(sql_type = diesel::sql_types::BigInt)]
    spend_micros_reserved_month: i64,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::BigInt>)]
    tokens_limit_day: Option<i64>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::BigInt>)]
    tokens_limit_month: Option<i64>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::BigInt>)]
    spend_micros_limit_day: Option<i64>,
    #[diesel(sql_type = diesel::sql_types::Nullable<diesel::sql_types::BigInt>)]
    spend_micros_limit_month: Option<i64>,
}

fn default_llm_limits(plan_id: &str) -> (Option<i64>, Option<i64>, Option<i64>, Option<i64>) {
    // Keep in sync with botbilling::llm_budget *_LLM_* constants.
    match plan_id {
        "free" => (Some(50_000), Some(500_000), Some(200_000), Some(2_000_000)),
        "shared" => (Some(200_000), Some(2_000_000), Some(1_000_000), Some(10_000_000)),
        _ => (None, None, None, None),
    }
}

pub(super) fn llm_budget_json(conn: &mut diesel::PgConnection, user_id: Uuid) -> serde_json::Value {
    let org_id = diesel::sql_query(
        "SELECT org_id FROM user_organizations WHERE user_id = $1 \
         ORDER BY COALESCE(is_default, false) DESC, joined_at ASC LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(user_id)
    .get_result::<UserOrgRow>(conn)
    .ok()
    .map(|row| row.org_id)
    .filter(|id| !id.is_nil());
    let Some(org_id) = org_id else {
        return serde_json::Value::Null;
    };
    let account = diesel::sql_query(
        "SELECT plan_id, day_start::text AS day_start, month_start::text AS month_start, \
                (CASE WHEN day_start = CURRENT_DATE THEN tokens_used_day ELSE 0 END)::bigint AS tokens_used_day, \
                (CASE WHEN day_start = CURRENT_DATE THEN tokens_reserved_day ELSE 0 END)::bigint AS tokens_reserved_day, \
                (CASE WHEN month_start = DATE_TRUNC('month', CURRENT_DATE)::date THEN tokens_used_month ELSE 0 END)::bigint AS tokens_used_month, \
                (CASE WHEN month_start = DATE_TRUNC('month', CURRENT_DATE)::date THEN tokens_reserved_month ELSE 0 END)::bigint AS tokens_reserved_month, \
                (CASE WHEN day_start = CURRENT_DATE THEN spend_micros_used_day ELSE 0 END)::bigint AS spend_micros_used_day, \
                (CASE WHEN day_start = CURRENT_DATE THEN spend_micros_reserved_day ELSE 0 END)::bigint AS spend_micros_reserved_day, \
                (CASE WHEN month_start = DATE_TRUNC('month', CURRENT_DATE)::date THEN spend_micros_used_month ELSE 0 END)::bigint AS spend_micros_used_month, \
                (CASE WHEN month_start = DATE_TRUNC('month', CURRENT_DATE)::date THEN spend_micros_reserved_month ELSE 0 END)::bigint AS spend_micros_reserved_month, \
                tokens_limit_day, tokens_limit_month, spend_micros_limit_day, spend_micros_limit_month \
         FROM llm_budget_accounts WHERE org_id = $1 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(org_id)
    .get_result::<LlmBudgetRow>(conn)
    .ok();
    if let Some(row) = account {
        return json!({
            "source": "llm_budget_accounts",
            "org_id": org_id,
            "plan_id": row.plan_id,
            "day_start": row.day_start,
            "month_start": row.month_start,
            "tokens_used_day": row.tokens_used_day.max(0),
            "tokens_reserved_day": row.tokens_reserved_day.max(0),
            "tokens_used_month": row.tokens_used_month.max(0),
            "tokens_reserved_month": row.tokens_reserved_month.max(0),
            "spend_micros_used_day": row.spend_micros_used_day.max(0),
            "spend_micros_reserved_day": row.spend_micros_reserved_day.max(0),
            "spend_micros_used_month": row.spend_micros_used_month.max(0),
            "spend_micros_reserved_month": row.spend_micros_reserved_month.max(0),
            "tokens_limit_day": row.tokens_limit_day,
            "tokens_limit_month": row.tokens_limit_month,
            "spend_micros_limit_day": row.spend_micros_limit_day,
            "spend_micros_limit_month": row.spend_micros_limit_month,
        });
    }
    // No turn has touched the ledger yet: resolve the persisted plan and
    // publish the catalog allowance with zero usage.
    #[derive(diesel::QueryableByName)]
    struct PlanOnlyRow {
        #[diesel(sql_type = diesel::sql_types::Text)]
        plan_id: String,
    }
    let plan_id = diesel::sql_query(
        "SELECT CASE \
            WHEN lower(COALESCE(br.description, '')) LIKE '%private%' THEN 'private-cloud' \
            WHEN lower(COALESCE(br.description, '')) LIKE '%standard%' \
              OR lower(COALESCE(br.description, '')) LIKE '%shared%' \
              OR COALESCE(br.amount, 0) > 0 THEN 'shared' \
            ELSE 'free' END AS plan_id \
         FROM organizations o \
         LEFT JOIN LATERAL ( \
             SELECT r.description, r.amount FROM billing_recurring r \
             WHERE r.status IN ('active', 'trialing') \
               AND (r.org_id = o.org_id OR r.branch_id IN (SELECT b.id FROM branches b WHERE b.org_id = o.org_id)) \
             ORDER BY r.created_at DESC LIMIT 1 \
         ) br ON TRUE \
         WHERE o.org_id = $1 LIMIT 1",
    )
    .bind::<diesel::sql_types::Uuid, _>(org_id)
    .get_result::<PlanOnlyRow>(conn)
    .map(|row| row.plan_id)
    .unwrap_or_else(|_| "free".to_string());
    let (tokens_day, tokens_month, spend_day, spend_month) = default_llm_limits(&plan_id);
    json!({
        "source": "plan_catalog",
        "org_id": org_id,
        "plan_id": plan_id,
        "tokens_used_day": 0,
        "tokens_reserved_day": 0,
        "tokens_used_month": 0,
        "tokens_reserved_month": 0,
        "spend_micros_used_day": 0,
        "spend_micros_reserved_day": 0,
        "spend_micros_used_month": 0,
        "spend_micros_reserved_month": 0,
        "tokens_limit_day": tokens_day,
        "tokens_limit_month": tokens_month,
        "spend_micros_limit_day": spend_day,
        "spend_micros_limit_month": spend_month,
    })
}

