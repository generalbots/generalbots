//! Central organization entitlement policy (#4651).
//!
//! Plan identity comes from the explicit `billing_recurring.plan_key` column;
//! free-text descriptions and amounts are only accepted as a tightly validated
//! legacy fallback and ambiguous/unknown contracts are rejected. Every
//! creation path can ask the same module for the organization plan, compare
//! the current count (plus in-flight reservations) against the catalog limits
//! and receive an actionable upgrade error.

use crate::plans::canonical_plan_id;
use crate::{default_product_config, LimitValue, PlanLimits};
use diesel::deserialize::QueryableByName;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Nullable, Text, Uuid as SqlUuid};
use std::fmt;
use uuid::Uuid;

pub const FREE_PLAN_KEY: &str = "free";
pub const STANDARD_PLAN_KEY: &str = "shared";
pub const PRIVATE_CLOUD_PLAN_KEY: &str = "private-cloud";
pub const UPGRADE_PLAN_KEY: &str = "shared";
pub const UPGRADE_URL: &str = "/cloud/plans?plan=shared";

/// Resource families governed by organization plan limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum EntitlementResource {
    Bots,
    Users,
    Workspaces,
    Apps,
    KbDocuments,
}

impl EntitlementResource {
    pub fn key(self) -> &'static str {
        match self {
            Self::Bots => "bots",
            Self::Users => "users",
            Self::Workspaces => "workspaces",
            Self::Apps => "apps",
            Self::KbDocuments => "kb_documents",
        }
    }

    pub fn singular(self) -> &'static str {
        match self {
            Self::Bots => "bot",
            Self::Users => "user",
            Self::Workspaces => "workspace",
            Self::Apps => "app",
            Self::KbDocuments => "knowledge-base document",
        }
    }

    pub fn plural(self) -> &'static str {
        match self {
            Self::Bots => "bots",
            Self::Users => "users",
            Self::Workspaces => "workspaces",
            Self::Apps => "apps",
            Self::KbDocuments => "knowledge-base documents",
        }
    }
}

/// Why a persisted contract could not be mapped to a canonical plan key.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlanIdentityError {
    MissingPlanKey,
    UnknownPlanKey(String),
    AmbiguousContract(String),
}

impl fmt::Display for PlanIdentityError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::MissingPlanKey => write!(
                formatter,
                "billing contract has no explicit plan_key; backfill or review it before enforcing entitlements"
            ),
            Self::UnknownPlanKey(key) => write!(
                formatter,
                "billing contract has unknown plan_key '{key}'; expected free, shared or private-cloud"
            ),
            Self::AmbiguousContract(description) => write!(
                formatter,
                "billing contract description '{description}' contains more than one plan identity"
            ),
        }
    }
}

impl std::error::Error for PlanIdentityError {}

/// Pure plan identity resolution for a persisted recurring contract.
///
/// An explicit `plan_key` always wins, even when the free-text description or
/// the amount was perturbed. A description is only used when `plan_key` is
/// absent and it names exactly one plan; ambiguous or unknown contracts are
/// rejected instead of silently becoming Standard.
pub fn resolve_plan_key_for_contract(
    plan_key: Option<&str>,
    description: Option<&str>,
    _amount_minor: i64,
) -> Result<String, PlanIdentityError> {
    if let Some(raw) = plan_key.map(str::trim).filter(|value| !value.is_empty()) {
        return canonical_plan_id(raw)
            .map(str::to_string)
            .ok_or_else(|| PlanIdentityError::UnknownPlanKey(raw.to_string()));
    }

    let lowered = description.unwrap_or("").trim().to_ascii_lowercase();
    if lowered.is_empty() {
        return Err(PlanIdentityError::MissingPlanKey);
    }
    let mentions_private = lowered.contains("private");
    let mentions_shared = lowered.contains("standard") || lowered.contains("shared");
    let mentions_free = lowered.contains("free");
    let matches = mentions_private as u8 + mentions_shared as u8 + mentions_free as u8;
    if matches > 1 {
        return Err(PlanIdentityError::AmbiguousContract(
            description.unwrap_or("").to_string(),
        ));
    }
    if mentions_private {
        Ok(PRIVATE_CLOUD_PLAN_KEY.to_string())
    } else if mentions_shared {
        Ok(STANDARD_PLAN_KEY.to_string())
    } else if mentions_free {
        Ok(FREE_PLAN_KEY.to_string())
    } else {
        Err(PlanIdentityError::MissingPlanKey)
    }
}

/// Catalog limits for a canonical plan key.
pub fn plan_limits(plan_id: &str) -> Result<PlanLimits, PlanIdentityError> {
    let key = canonical_plan_id(plan_id)
        .ok_or_else(|| PlanIdentityError::UnknownPlanKey(plan_id.to_string()))?;
    let config = default_product_config();
    config
        .plans
        .get(key)
        .map(|plan| plan.limits.clone())
        .ok_or_else(|| PlanIdentityError::UnknownPlanKey(plan_id.to_string()))
}

/// Limit for one entitlement resource. Workspaces follow the bot/workspace
/// allowance shown by the Cloud plan UI (`default_product_config` has no
/// separate workspace field).
pub fn limit_for_resource(
    plan_id: &str,
    resource: EntitlementResource,
) -> Result<LimitValue, PlanIdentityError> {
    let limits = plan_limits(plan_id)?;
    Ok(match resource {
        EntitlementResource::Bots | EntitlementResource::Workspaces => limits.bots,
        EntitlementResource::Users => limits.users,
        EntitlementResource::Apps => limits.apps,
        EntitlementResource::KbDocuments => limits.kb_documents,
    })
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EntitlementDecision {
    pub plan_id: String,
    pub resource: EntitlementResource,
    pub limit: Option<u64>,
    pub current: u64,
    pub pending: u64,
    pub remaining: Option<u64>,
    pub allowed: bool,
}

impl EntitlementDecision {
    pub fn at_limit(&self) -> bool {
        !self.allowed
    }
}

/// Evaluate one more unit of `resource` against committed `current` usage and
/// in-flight `pending` reservations. Exactly reaching the cap is allowed; the
/// next reservation is refused.
pub fn evaluate_entitlement(
    plan_id: &str,
    resource: EntitlementResource,
    current: u64,
    pending: u64,
) -> Result<EntitlementDecision, PlanIdentityError> {
    let key = canonical_plan_id(plan_id)
        .ok_or_else(|| PlanIdentityError::UnknownPlanKey(plan_id.to_string()))?
        .to_string();
    let limit = limit_for_resource(&key, resource)?;
    let occupied = current.saturating_add(pending);
    match limit {
        LimitValue::Unlimited => Ok(EntitlementDecision {
            plan_id: key,
            resource,
            limit: None,
            current,
            pending,
            remaining: None,
            allowed: true,
        }),
        LimitValue::Limited(max) => Ok(EntitlementDecision {
            plan_id: key,
            resource,
            limit: Some(max),
            current,
            pending,
            remaining: Some(max.saturating_sub(occupied)),
            allowed: occupied < max,
        }),
    }
}

pub fn actionable_upgrade_message(decision: &EntitlementDecision) -> String {
    match decision.limit {
        Some(max) => format!(
            "The {} plan allows {} {}. You already have {} ({} pending). Upgrade to Standard at {} or remove an existing {} before trying again.",
            decision.plan_id,
            max,
            decision.resource.plural(),
            decision.current,
            decision.pending,
            UPGRADE_URL,
            decision.resource.singular(),
        ),
        None => format!(
            "The {} plan does not allow another {} right now.",
            decision.plan_id,
            decision.resource.singular()
        ),
    }
}

/// Error returned by entitlement resolution or transactional enforcement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntitlementError {
    PlanIdentity(PlanIdentityError),
    LimitExceeded(EntitlementDecision),
    Conflict(String),
    Database(String),
}

impl fmt::Display for EntitlementError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::PlanIdentity(error) => write!(formatter, "{error}"),
            Self::LimitExceeded(decision) => {
                write!(formatter, "{}", actionable_upgrade_message(decision))
            }
            Self::Conflict(message) => write!(formatter, "{message}"),
            Self::Database(message) => write!(formatter, "{message}"),
        }
    }
}

impl std::error::Error for EntitlementError {}

impl From<PlanIdentityError> for EntitlementError {
    fn from(error: PlanIdentityError) -> Self {
        Self::PlanIdentity(error)
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn explicit_plan_key_cannot_be_spoofed_by_description_or_amount() {
        assert_eq!(
            resolve_plan_key_for_contract(
                Some("free"),
                Some("Private Cloud Standard shared"),
                999_999
            ),
            Ok("free".to_string())
        );
        assert_eq!(
            resolve_plan_key_for_contract(Some("Standard"), Some("Free Plan"), 0),
            Ok("shared".to_string())
        );
        assert_eq!(
            resolve_plan_key_for_contract(Some("private_cloud"), None, 1),
            Ok("private-cloud".to_string())
        );
    }

    #[test]
    fn unknown_and_ambiguous_contracts_are_rejected() {
        assert_eq!(
            resolve_plan_key_for_contract(Some("enterprise"), None, 999),
            Err(PlanIdentityError::UnknownPlanKey("enterprise".to_string()))
        );
        assert_eq!(
            resolve_plan_key_for_contract(None, None, 399),
            Err(PlanIdentityError::MissingPlanKey)
        );
        assert_eq!(
            resolve_plan_key_for_contract(Some("  "), Some("Free Plan"), 0),
            Ok("free".to_string())
        );
        assert!(matches!(
            resolve_plan_key_for_contract(None, Some("Shared Private bundle"), 0),
            Err(PlanIdentityError::AmbiguousContract(_))
        ));
        assert!(matches!(
            resolve_plan_key_for_contract(None, Some("Mystery contract"), 399),
            Err(PlanIdentityError::MissingPlanKey)
        ));
    }

    #[test]
    fn catalog_limits_match_default_product_config_for_every_resource() {
        let free = default_product_config();
        let limits = &free.plans.get("free").expect("free catalog").limits;
        assert_eq!(
            limit_for_resource("free", EntitlementResource::Bots),
            Ok(limits.bots)
        );
        assert_eq!(
            limit_for_resource("free", EntitlementResource::Users),
            Ok(limits.users)
        );
        assert_eq!(
            limit_for_resource("free", EntitlementResource::Workspaces),
            Ok(limits.bots)
        );
        assert_eq!(
            limit_for_resource("free", EntitlementResource::Apps),
            Ok(limits.apps)
        );
        assert_eq!(
            limit_for_resource("free", EntitlementResource::KbDocuments),
            Ok(limits.kb_documents)
        );
        let shared = &free.plans.get("shared").expect("shared catalog").limits;
        assert_eq!(
            limit_for_resource("shared", EntitlementResource::Bots),
            Ok(shared.bots)
        );
        assert_eq!(
            limit_for_resource("shared", EntitlementResource::Users),
            Ok(shared.users)
        );
        assert_eq!(
            limit_for_resource("shared", EntitlementResource::Apps),
            Ok(shared.apps)
        );
        assert_eq!(
            limit_for_resource("shared", EntitlementResource::KbDocuments),
            Ok(shared.kb_documents)
        );
    }

    #[test]
    fn limits_block_last_slot_and_pending_reservations() {
        let free = evaluate_entitlement("free", EntitlementResource::Bots, 0, 0)
            .expect("free decision");
        assert!(free.allowed);
        assert_eq!(free.remaining, Some(1));

        let last_slot = evaluate_entitlement("free", EntitlementResource::Bots, 0, 1)
            .expect("pending decision");
        assert!(!last_slot.allowed);
        assert!(last_slot.at_limit());
        assert_eq!(last_slot.remaining, Some(0));

        let over_limit = evaluate_entitlement("free", EntitlementResource::Bots, 3, 2)
            .expect("over-limit decision");
        assert!(!over_limit.allowed);
        assert_eq!(over_limit.remaining, Some(0));

        let standard = evaluate_entitlement("shared", EntitlementResource::Users, 4, 0)
            .expect("standard decision");
        assert!(standard.allowed);
        assert_eq!(standard.limit, Some(5));

        let unlimited = evaluate_entitlement("private-cloud", EntitlementResource::Bots, 99, 99)
            .expect("unlimited decision");
        assert!(unlimited.allowed);
        assert_eq!(unlimited.limit, None);
    }

    #[test]
    fn denied_decision_carries_actionable_upgrade_message() {
        let decision = evaluate_entitlement("free", EntitlementResource::Bots, 1, 0)
            .expect("decision");
        assert!(!decision.allowed);
        let message = actionable_upgrade_message(&decision);
        assert!(message.contains("free"));
        assert!(message.contains("1 bots"));
        assert!(message.contains(UPGRADE_URL));
        let error = EntitlementError::LimitExceeded(decision);
        assert!(error.to_string().contains("Upgrade to Standard"));
    }

    #[test]
    fn workspace_and_app_and_kb_limits_are_enforced_in_memory() {
        assert!(!evaluate_entitlement("free", EntitlementResource::Workspaces, 1, 0)
            .expect("workspace decision")
            .allowed);
        assert!(evaluate_entitlement("free", EntitlementResource::Apps, 100, 0)
            .expect("free apps are unlimited")
            .allowed);
        assert!(!evaluate_entitlement("shared", EntitlementResource::Apps, 5, 0)
            .expect("shared apps decision")
            .allowed);
        assert!(!evaluate_entitlement("free", EntitlementResource::KbDocuments, 10, 0)
            .expect("kb decision")
            .allowed);
    }
}
