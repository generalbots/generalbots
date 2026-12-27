//! Provider offer revision quota policy validation and visibility (#4655).

use botbilling::partner_quota::{
    prepare_offer_requirements, snapshot_from_requirements, PartnerQuotaError,
    PreparedOfferRequirements,
};
use chrono::{DateTime, Utc};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Jsonb, Nullable, Text, Timestamptz, Uuid as SqlUuid};
use serde_json::{json, Value};
use uuid::Uuid;

use crate::provider_workspace::model::ProviderError;

pub fn map_partner_quota_error(error: PartnerQuotaError) -> ProviderError {
    match error {
        PartnerQuotaError::CrossProviderPolicy { .. }
        | PartnerQuotaError::CrossBranchPolicy { .. }
        | PartnerQuotaError::ContractScopeMismatch
        | PartnerQuotaError::ContractProviderMissing => ProviderError::Forbidden,
        PartnerQuotaError::OfferRevisionNotFound { .. }
        | PartnerQuotaError::OfferRevisionConflict { .. }
        | PartnerQuotaError::PinnedSnapshotMissing(_)
        | PartnerQuotaError::PinnedSnapshotConflict(_)
        | PartnerQuotaError::UnknownPlan(_)
        | PartnerQuotaError::AmbiguousPolicy(_) => ProviderError::Conflict(error.to_string()),
        PartnerQuotaError::Database(_) => ProviderError::Database,
        _ => ProviderError::InvalidInput(error.to_string()),
    }
}

/// Validate partner `requirements` before inserting an immutable offer
/// revision. Self-service publishers can never carry operator overrides.
pub fn prepare_provider_offer_requirements(
    provider_org_id: Uuid,
    provider_branch_id: Uuid,
    requirements: &Value,
) -> Result<PreparedOfferRequirements, ProviderError> {
    prepare_offer_requirements(
        requirements,
        provider_org_id,
        provider_branch_id,
        None,
    )
    .map_err(map_partner_quota_error)
}

/// Structured quota visibility for a stored offer revision row.
pub fn offer_quota_payload(
    provider_org_id: Uuid,
    provider_branch_id: Uuid,
    offer_id: Uuid,
    plan: &str,
    revision: u64,
    published_at: Option<DateTime<Utc>>,
    requirements: &Value,
) -> Value {
    match snapshot_from_requirements(
        provider_org_id,
        provider_branch_id,
        offer_id,
        plan,
        revision,
        published_at,
        requirements,
    ) {
        Ok(Some(snapshot)) => json!({
            "present": true,
            "valid": true,
            "schema_version": snapshot.schema_version,
            "plan": snapshot.plan,
            "offer_revision": snapshot.offer_revision,
            "policy_sha256": snapshot.policy_sha256,
            "policy": snapshot.policy,
            "operator_override": snapshot.operator_override,
        }),
        Ok(None) => json!({
            "present": false,
            "valid": true,
        }),
        Err(error) => json!({
            "present": true,
            "valid": false,
            "error": error.to_string(),
        }),
    }
}

/// Audit details attached to `offer_revision_publish` entries.
pub fn offer_publish_audit_details(prepared: &PreparedOfferRequirements) -> Value {
    match &prepared.quota {
        Some(quota) => json!({
            "quota_policy_present": true,
            "quota_policy_schema_version": quota.policy.schema_version,
            "quota_policy_sha256": quota.policy_sha256,
            "quota_policy": quota.policy,
            "operator_override": quota.operator_override,
        }),
        None => json!({ "quota_policy_present": false }),
    }
}

#[derive(QueryableByName)]
struct PartnerPlanAuditRow {
    #[diesel(sql_type = Text)]
    action: String,
    #[diesel(sql_type = Text)]
    entity: String,
    #[diesel(sql_type = Nullable<Text>)]
    entity_id: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    reason: Option<String>,
    #[diesel(sql_type = Jsonb)]
    details: Value,
    #[diesel(sql_type = Timestamptz)]
    created_at: DateTime<Utc>,
}

/// Read operator-visible partner plan definition and pin audit entries for
/// one provider organization (bounded to 100 rows).
pub fn list_partner_plan_audit(
    conn: &mut PgConnection,
    provider_org_id: Uuid,
    limit: i64,
) -> Result<Vec<Value>, ProviderError> {
    let limit = limit.clamp(1, 100);
    let rows = diesel::sql_query(
        "SELECT action, entity, entity_id, reason, details, created_at \
           FROM provider_audit_log \
          WHERE provider_org_id = $1 \
            AND action IN ('offer_revision_publish', 'partner_quota_pin') \
          ORDER BY created_at DESC, id DESC LIMIT $2",
    )
    .bind::<SqlUuid, _>(provider_org_id)
    .bind::<BigInt, _>(limit)
    .load::<PartnerPlanAuditRow>(conn)
    .map_err(|_| ProviderError::Database)?;
    Ok(rows
        .into_iter()
        .map(|row| {
            json!({
                "action": row.action,
                "entity": row.entity,
                "entity_id": row.entity_id,
                "reason": row.reason,
                "details": row.details,
                "created_at": row.created_at,
            })
        })
        .collect())
}
