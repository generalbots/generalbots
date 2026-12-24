use super::{
    evaluate_entitlement, plan_limits, resolve_plan_key_for_contract, EntitlementDecision,
    EntitlementError, EntitlementResource, FREE_PLAN_KEY,
};
use crate::PlanLimits;
use diesel::deserialize::QueryableByName;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Nullable, Text, Uuid as SqlUuid};
use diesel::OptionalExtension;
use uuid::Uuid;

impl From<diesel::result::Error> for EntitlementError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Database(error.to_string())
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ResolvedOrgPlan {
    pub org_id: Uuid,
    pub branch_id: Option<Uuid>,
    pub plan_id: String,
}

#[derive(QueryableByName)]
struct ContractRow {
    #[diesel(sql_type = Nullable<Text>)]
    plan_key: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    description: Option<String>,
    #[diesel(sql_type = BigInt)]
    amount_minor: i64,
}

#[derive(QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    count: i64,
}

/// Resolve the organization's active/trialing contract through its explicit
/// plan key. Missing contracts fall back to Free; unknown or ambiguous
/// contracts return an error (fail closed).
pub fn resolve_org_plan(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Option<Uuid>,
) -> Result<ResolvedOrgPlan, EntitlementError> {
    let contract = diesel::sql_query(
        "SELECT br.plan_key, br.description, COALESCE(br.amount, 0)::bigint AS amount_minor \
         FROM billing_recurring br \
         JOIN branches b ON b.id = br.branch_id \
         WHERE br.status IN ('active', 'trialing') \
           AND (($2::uuid IS NOT NULL AND br.branch_id = $2) \
                OR br.org_id = $1 OR b.org_id = $1) \
         ORDER BY CASE WHEN $2::uuid IS NOT NULL AND br.branch_id = $2 THEN 0 ELSE 1 END, \
                  br.updated_at DESC, br.created_at DESC \
         LIMIT 1",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<Nullable<SqlUuid>, _>(branch_id)
    .get_result::<ContractRow>(conn)
    .optional()?;

    let plan_id = match contract {
        Some(row) => resolve_plan_key_for_contract(
            row.plan_key.as_deref(),
            row.description.as_deref(),
            row.amount_minor,
        )?,
        None => FREE_PLAN_KEY.to_string(),
    };
    Ok(ResolvedOrgPlan {
        org_id,
        branch_id,
        plan_id,
    })
}

/// Count committed active usage for one resource family.
pub fn count_org_resource(
    conn: &mut PgConnection,
    org_id: Uuid,
    resource: EntitlementResource,
) -> Result<u64, EntitlementError> {
    let sql = match resource {
        EntitlementResource::Bots => {
            "SELECT COUNT(*)::bigint AS count FROM bots b \
             WHERE b.org_id = $1 AND COALESCE(b.is_active, true) = true"
        }
        EntitlementResource::Users => {
            "SELECT ((SELECT COUNT(*) FROM user_organizations WHERE org_id = $1) \
                   + (SELECT COUNT(*) FROM organization_invitations \
                      WHERE org_id = $1 AND status = 'pending'))::bigint AS count"
        }
        EntitlementResource::Workspaces => {
            "SELECT COUNT(*)::bigint AS count FROM cloud_workspaces WHERE org_id = $1"
        }
        EntitlementResource::Apps => {
            "SELECT COUNT(*)::bigint AS count FROM generated_apps ga \
             JOIN bots b ON b.id = ga.bot_id \
             WHERE b.org_id = $1 AND COALESCE(ga.is_active, true) = true"
        }
        EntitlementResource::KbDocuments => {
            "SELECT COUNT(*)::bigint AS count FROM drive_files df \
             JOIN branches b ON b.id = df.branch_id \
             WHERE b.org_id = $1 AND df.file_type IN ('kb', 'gbkb') \
               AND COALESCE(df.file_path, '') NOT LIKE '.trash/%'"
        }
    };
    let row = diesel::sql_query(sql)
        .bind::<SqlUuid, _>(org_id)
        .get_result::<CountRow>(conn)?;
    Ok(row.count.max(0) as u64)
}

/// Serialize entitlement mutations for one organization/resource pair inside
/// the caller's transaction.
pub fn lock_org_entitlement_tx(
    conn: &mut PgConnection,
    org_id: Uuid,
    resource: EntitlementResource,
) -> Result<(), EntitlementError> {
    let key = format!("entitlement:{}:{}", org_id, resource.key());
    diesel::sql_query("SELECT pg_advisory_xact_lock(hashtext($1))")
        .bind::<Text, _>(&key)
        .execute(conn)?;
    Ok(())
}

/// Check that one more unit of `resource` is allowed. Must run inside a
/// transaction so the advisory lock is held through the subsequent insert.
pub fn assert_org_entitlement_with_pending_tx(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Option<Uuid>,
    resource: EntitlementResource,
    pending: u64,
) -> Result<EntitlementDecision, EntitlementError> {
    lock_org_entitlement_tx(conn, org_id, resource)?;
    let resolved = resolve_org_plan(conn, org_id, branch_id)?;
    let current = count_org_resource(conn, org_id, resource)?;
    let decision = evaluate_entitlement(&resolved.plan_id, resource, current, pending)?;
    if !decision.allowed {
        return Err(EntitlementError::LimitExceeded(decision));
    }
    Ok(decision)
}

pub fn assert_org_entitlement_tx(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Option<Uuid>,
    resource: EntitlementResource,
) -> Result<EntitlementDecision, EntitlementError> {
    assert_org_entitlement_with_pending_tx(conn, org_id, branch_id, resource, 0)
}

/// Run `body` in a transaction that holds the organization/resource advisory
/// lock and has passed the limit check. This makes last-slot reservations
/// concurrency-safe: concurrent callers serialize on the lock and the loser
/// sees the committed winner.
pub fn with_org_entitlement<T, F>(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Option<Uuid>,
    resource: EntitlementResource,
    body: F,
) -> Result<T, EntitlementError>
where
    F: FnOnce(&mut PgConnection) -> Result<T, EntitlementError>,
{
    conn.transaction::<T, EntitlementError, _>(|tx| {
        assert_org_entitlement_with_pending_tx(tx, org_id, branch_id, resource, 0)?;
        body(tx)
    })
}

/// Plan id and catalog limits for an organization (used by stats surfaces).
pub fn org_plan_limits(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Option<Uuid>,
) -> Result<(String, PlanLimits), EntitlementError> {
    let resolved = resolve_org_plan(conn, org_id, branch_id)?;
    let limits = plan_limits(&resolved.plan_id)?;
    Ok((resolved.plan_id, limits))
}
