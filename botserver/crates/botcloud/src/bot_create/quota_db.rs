//! Contract and quota database operations for bot creation.

use super::quota::{allowance_for, allowance_with_limit, plan_id_from_contract, standard_comparison_for};
use super::service_db::{db_error, CountRow};
use super::types::*;
use botbilling::partner_quota::{resolve_partner_contract_with_conn, ContractResolutionInput};
use diesel::deserialize::QueryableByName;
use diesel::prelude::*;
use diesel::sql_types::{Nullable, Text, Uuid as SqlUuid};
use uuid::Uuid;

#[derive(QueryableByName)]
pub(super) struct ContractRow {
    #[diesel(sql_type = SqlUuid)]
    pub id: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    pub plan_key: Option<String>,
}

#[derive(Debug)]
pub(super) struct QuotaSnapshot {
    pub plan_id: String,
    pub contract_id: Option<Uuid>,
    pub allowance: BotAllowance,
    pub comparison: Option<StandardComparison>,
}

pub(super) fn find_contract(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
) -> Result<Option<ContractRow>, BotCreateError> {
    diesel::sql_query(
        "SELECT br.id, br.plan_key \
         FROM billing_recurring br \
         JOIN branches b ON b.id = br.branch_id \
         WHERE br.status IN ('active', 'trialing') \
           AND (br.branch_id = $1 OR b.org_id = $2) \
         ORDER BY CASE WHEN br.branch_id = $1 THEN 0 ELSE 1 END, br.created_at ASC \
         LIMIT 1",
    )
    .bind::<SqlUuid, _>(branch_id)
    .bind::<SqlUuid, _>(org_id)
    .get_result::<ContractRow>(conn)
    .optional()
    .map_err(|error| db_error("find contract", error))
}

pub(super) fn contract_lock_key(contract_id: Option<Uuid>, branch_id: Uuid) -> String {
    format!(
        "bot-create:{}",
        contract_id.unwrap_or(branch_id).to_string()
    )
}

pub(super) fn advisory_lock_contract(
    conn: &mut PgConnection,
    contract_id: Option<Uuid>,
    branch_id: Uuid,
) -> Result<(), BotCreateError> {
    let key = contract_lock_key(contract_id, branch_id);
    diesel::sql_query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind::<Text, _>(&key)
        .execute(conn)
        .map_err(|error| db_error("contract lock", error))?;
    Ok(())
}

pub(super) fn quota_snapshot(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Uuid,
    contract: Option<&ContractRow>,
    exclude_job: Option<Uuid>,
) -> Result<QuotaSnapshot, BotCreateError> {
    // Use the requested branch, even if find_contract fell back to another
    // branch in the same organization. A branch-specific pin must not leak.
    let policy = match contract {
        Some(row) => resolve_partner_contract_with_conn(
            conn,
            &ContractResolutionInput {
                contract_id: row.id,
                plan_key: row.plan_key.clone(),
                org_id,
                branch_id: Some(branch_id),
            },
        )
        .map_err(|error| super::scope::maps_internal("partner bot quota", error.to_string()))?,
        None => None,
    };
    let plan_id = match (&policy, contract) {
        (Some(pin), _) => pin.plan_id.clone(),
        (None, Some(row)) => plan_id_from_contract(row.plan_key.as_deref(), None, 0).map_err(|error| {
            BotCreateError::InvalidContract {
                message: error.to_string(),
            }
        })?,
        (None, None) => "free".to_string(),
    };
    let used = diesel::sql_query(
        "SELECT COUNT(*) AS count FROM bots b \
         JOIN branches br ON br.id = b.branch_id \
         WHERE br.org_id = $1 AND COALESCE(b.is_active, true) = true \
           AND NOT EXISTS ( \
             SELECT 1 FROM cloud_bot_provisions p \
             WHERE p.bot_id = b.id AND p.status IN ('pending', 'failed') AND p.reserved_slot = true \
           )",
    )
    .bind::<SqlUuid, _>(org_id)
    .get_result::<CountRow>(conn)
    .map_err(|error| db_error("count bots", error))?
    .count
    .max(0) as u64;
    let pending = diesel::sql_query(
        "SELECT COUNT(*) AS count FROM cloud_bot_provisions p \
         WHERE p.org_id = $1 AND p.status IN ('pending', 'failed') AND p.reserved_slot = true \
           AND ($2::uuid IS NULL OR p.id <> $2)",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<Nullable<SqlUuid>, _>(exclude_job)
    .get_result::<CountRow>(conn)
    .map_err(|error| db_error("count pending bots", error))?
    .count
    .max(0) as u64;
    let allowance = match &policy {
        Some(pin) => allowance_with_limit(&plan_id, pin.policy.bots, used, pending),
        None => allowance_for(&plan_id, used, pending),
    };
    let comparison = if allowance.at_limit && policy.is_none() {
        standard_comparison_for(&plan_id)
    } else {
        None
    };
    Ok(QuotaSnapshot {
        plan_id,
        contract_id: contract.map(|row| row.id),
        allowance,
        comparison,
    })
}

pub(super) fn slug_in_use(
    conn: &mut PgConnection,
    slug: &str,
    exclude_bot: Option<Uuid>,
    exclude_job: Option<Uuid>,
) -> Result<bool, BotCreateError> {
    let bot_count = diesel::sql_query(
        "SELECT COUNT(*) AS count FROM bots WHERE slug = $1 AND ($2::uuid IS NULL OR id <> $2)",
    )
    .bind::<Text, _>(slug)
    .bind::<Nullable<SqlUuid>, _>(exclude_bot)
    .get_result::<CountRow>(conn)
    .map_err(|error| db_error("bot slug count", error))?
    .count;
    if bot_count > 0 {
        return Ok(true);
    }
    let job_count = diesel::sql_query(
        "SELECT COUNT(*) AS count FROM cloud_bot_provisions \
         WHERE bot_slug = $1 AND status IN ('pending', 'ready') \
           AND ($2::uuid IS NULL OR id <> $2)",
    )
    .bind::<Text, _>(slug)
    .bind::<Nullable<SqlUuid>, _>(exclude_job)
    .get_result::<CountRow>(conn)
    .map_err(|error| db_error("job slug count", error))?
    .count;
    Ok(job_count > 0)
}

/// Collects taken collision candidates near `base` with at most 12 indexed
/// lookups instead of loading the whole bots table.
pub(super) fn collision_taken_near(
    conn: &mut PgConnection,
    base: &str,
) -> Result<Vec<String>, BotCreateError> {
    let mut taken = vec![base.to_string()];
    for index in 2..=12u32 {
        let suffix = format!("-{index}");
        let max_base = super::name::MAX_BOT_ADDRESS_LEN.saturating_sub(suffix.len());
        let truncated: String = base.chars().take(max_base).collect();
        let candidate = format!("{}{suffix}", truncated.trim_end_matches('-'));
        if slug_in_use(conn, &candidate, None, None)? {
            taken.push(candidate);
        }
    }
    Ok(taken)
}

pub(super) fn bot_insert_error(error: String, slug: &str) -> BotCreateError {
    let lower = error.to_lowercase();
    if lower.contains("duplicate key") || lower.contains("unique") {
        BotCreateError::NameCollision {
            name: slug.to_string(),
            suggestions: Vec::new(),
        }
    } else {
        tracing::error!("bot_create: insert bot: {error}");
        BotCreateError::Internal
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lock_key_is_scoped_to_the_subscription_including_pooled_branches() {
        let contract = Uuid::new_v4();
        let branch_a = Uuid::new_v4();
        let branch_b = Uuid::new_v4();
        assert_eq!(
            contract_lock_key(Some(contract), branch_a),
            contract_lock_key(Some(contract), branch_b)
        );
        assert_ne!(
            contract_lock_key(Some(contract), branch_a),
            contract_lock_key(Some(Uuid::new_v4()), branch_a)
        );
        assert_eq!(
            contract_lock_key(None, branch_a),
            format!("bot-create:{branch_a}")
        );
    }
}
