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
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    branch_id: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    plan_key: Option<String>,
}

#[derive(QueryableByName)]
struct CountRow {
    #[diesel(sql_type = BigInt)]
    count: i64,
}

fn active_contract(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Option<Uuid>,
) -> Result<Option<ContractRow>, EntitlementError> {
    diesel::sql_query(
        "SELECT br.id, b.org_id, br.branch_id, br.plan_key \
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
    .optional().map_err(Into::into)
}

/// Resolve the organization's active/trialing contract through its explicit
/// plan key. Missing contracts fall back to Free; missing, unknown or
/// ambiguous plan keys return an error (fail closed).
pub fn resolve_org_plan(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Option<Uuid>,
) -> Result<ResolvedOrgPlan, EntitlementError> {
    let contract = active_contract(conn, org_id, branch_id)?;
    let plan_id = match contract {
        Some(row) => resolve_plan_key_for_contract(row.plan_key.as_deref(), None, 0)?,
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
                      WHERE org_id = $1 AND status = 'pending' \
                        AND (expires_at IS NULL OR expires_at > NOW())))::bigint AS count"
        }
        EntitlementResource::Workspaces => {
            "SELECT COUNT(*)::bigint AS count FROM cloud_workspaces cw \
             JOIN branches b ON b.id = cw.branch_id \
             WHERE b.org_id = $1"
        }
        EntitlementResource::Apps => {
            "SELECT ( \
                 (SELECT COUNT(*) FROM generated_apps ga \
                  JOIN bots b ON b.id = ga.bot_id \
                  WHERE b.org_id = $1 AND COALESCE(ga.is_active, true) = true) \
               + (SELECT COUNT(*) FROM vibe_projects vp \
                  WHERE vp.org_id = $1 AND LOWER(vp.project_type) IN ('apps', 'custom')) \
             )::bigint AS count"
        }
        EntitlementResource::KbDocuments => {
            "SELECT ( \
                 (SELECT COUNT(*) FROM drive_files df \
                  JOIN branches b ON b.id = df.branch_id \
                  WHERE b.org_id = $1 \
                    AND LOWER(TRIM(COALESCE(df.file_type, ''))) IN ('kb', 'gbkb') \
                    AND COALESCE(df.file_path, '') NOT LIKE '.trash/%') \
               + (SELECT COUNT(*) FROM kb_documents kd \
                  JOIN bots kb_bot ON kb_bot.id = kd.bot_id \
                  WHERE kb_bot.org_id = $1) \
             )::bigint AS count"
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
    let contract = active_contract(conn, org_id, branch_id)?;
    let current = count_org_resource(conn, org_id, resource)?;
    let decision = match contract {
        None => evaluate_entitlement(FREE_PLAN_KEY, resource, current, pending)?,
        Some(row) => {
            let input = crate::partner_quota::ContractResolutionInput {
                contract_id: row.id,
                org_id,
                branch_id: Some(row.branch_id),
                plan_key: row.plan_key.clone(),
            };
            let partner = crate::partner_quota::resolve_partner_contract_with_conn(conn, &input)
                .map_err(|_| EntitlementError::Conflict("Contract quota could not be verified".into()))?;
            if let Some(pin) = partner {
                if row.org_id != org_id || branch_id.is_some_and(|branch| branch != row.branch_id) {
                    return Err(EntitlementError::Conflict("Contract quota scope mismatch".into()));
                }
                let limit = partner_resource_limit(&pin.policy, resource);
                super::evaluate_entitlement_with_limit(pin.plan_id, resource, current, pending, limit)
            } else {
                let key = resolve_plan_key_for_contract(row.plan_key.as_deref(), None, 0)?;
                evaluate_entitlement(&key, resource, current, pending)?
            }
        }
    };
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

pub(super) fn partner_resource_limit(
    policy: &crate::partner_quota::QuotaPolicy,
    resource: EntitlementResource,
) -> crate::LimitValue {
    match resource {
        EntitlementResource::Bots | EntitlementResource::Workspaces => policy.bots,
        EntitlementResource::Users => policy.users,
        EntitlementResource::Apps => policy.apps,
        EntitlementResource::KbDocuments => policy.kb_documents,
    }
}
