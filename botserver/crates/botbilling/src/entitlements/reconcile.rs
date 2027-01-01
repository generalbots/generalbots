//! Idempotent over-limit reconciliation and plan-identity audit (#4651).
//!
//! The migration records initial overages and unreviewed contracts, but the
//! runtime needs a repeatable path too: plans can be downgraded, contracts can
//! be reviewed, and usage can grow. This module recomputes every organization
//! from the catalog limits, persists grandfathered overages in
//! `organization_entitlement_overages`, and records unresolved contracts in
//! `entitlement_plan_review`. Running it twice produces the same rows.

use super::{
    count_org_resource, limit_for_resource, overage_excess, resolve_plan_key_for_contract,
    EntitlementError, EntitlementResource,
};
use crate::LimitValue;
use diesel::deserialize::QueryableByName;
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Nullable, Text, Uuid as SqlUuid};
use diesel::OptionalExtension;
use serde::Serialize;
use uuid::Uuid;

const NIL_ORG: &str = "00000000-0000-0000-0000-000000000000";

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct EntitlementOverage {
    pub org_id: Uuid,
    pub branch_id: Option<Uuid>,
    pub plan_id: String,
    pub resource: EntitlementResource,
    pub used: u64,
    pub plan_limit: Option<u64>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct PlanReviewIssue {
    pub org_id: Uuid,
    pub branch_id: Option<Uuid>,
    pub subscription_id: Option<Uuid>,
    pub reason: String,
    pub description: Option<String>,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize)]
pub struct EntitlementReconciliationReport {
    pub orgs_scanned: usize,
    pub overages: Vec<EntitlementOverage>,
    pub plan_reviews: Vec<PlanReviewIssue>,
    pub cleared_overages: usize,
    pub cleared_plan_reviews: usize,
}

fn branch_label(branch_id: Option<Uuid>) -> String {
    branch_id
        .map(|id| id.to_string())
        .unwrap_or_else(|| "org".to_string())
}

fn limit_label(plan_limit: Option<u64>) -> String {
    plan_limit
        .map(|limit| limit.to_string())
        .unwrap_or_else(|| "unlimited".to_string())
}

impl EntitlementOverage {
    pub fn excess(&self) -> u64 {
        self.plan_limit
            .and_then(|limit| self.used.checked_sub(limit))
            .unwrap_or(0)
    }
}

/// Render overages as stable single-line operator entries. No secrets or
/// customer names are included, only organization/branch ids and plan usage.
pub fn format_overage_report(overages: &[EntitlementOverage]) -> String {
    let mut output = format!("entitlement_overages count={}", overages.len());
    for overage in overages {
        output.push_str(&format!(
            "\norg={} branch={} plan={} resource={} used={} limit={} excess={}",
            overage.org_id,
            branch_label(overage.branch_id),
            overage.plan_id,
            overage.resource.key(),
            overage.used,
            limit_label(overage.plan_limit),
            overage.excess(),
        ));
    }
    output
}

impl EntitlementReconciliationReport {
    /// Operator-readable summary with every overage and plan-review reason.
    pub fn operator_report(&self) -> String {
        let mut output = format!(
            "entitlement_reconciliation orgs_scanned={} overages={} plan_reviews={} cleared_overages={} cleared_plan_reviews={}",
            self.orgs_scanned,
            self.overages.len(),
            self.plan_reviews.len(),
            self.cleared_overages,
            self.cleared_plan_reviews
        );
        if !self.overages.is_empty() {
            output.push('\n');
            output.push_str(&format_overage_report(&self.overages));
        }
        for review in &self.plan_reviews {
            output.push_str(&format!(
                "\nplan_review org={} branch={} subscription={} reason={} description={}",
                review.org_id,
                branch_label(review.branch_id),
                review
                    .subscription_id
                    .map(|id| id.to_string())
                    .unwrap_or_else(|| "none".to_string()),
                review.reason,
                review.description.as_deref().unwrap_or(""),
            ));
        }
        output
    }

    /// Machine-readable report for an operator tool or API response.
    pub fn overage_report_json(&self) -> serde_json::Value {
        serde_json::to_value(self).unwrap_or(serde_json::Value::Null)
    }
}

#[derive(QueryableByName)]
struct OrgRow {
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    branch_id: Option<Uuid>,
}

#[derive(QueryableByName)]
struct ContractIdentityRow {
    #[diesel(sql_type = SqlUuid)]
    subscription_id: Uuid,
    #[diesel(sql_type = Nullable<Text>)]
    plan_key: Option<String>,
    #[diesel(sql_type = Nullable<Text>)]
    description: Option<String>,
    #[diesel(sql_type = Text)]
    amount_text: String,
}

#[derive(QueryableByName)]
struct OverageRow {
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
    #[diesel(sql_type = Nullable<SqlUuid>)]
    branch_id: Option<Uuid>,
    #[diesel(sql_type = Text)]
    plan_key: String,
    #[diesel(sql_type = Text)]
    resource: String,
    #[diesel(sql_type = BigInt)]
    used: i64,
    #[diesel(sql_type = Nullable<BigInt>)]
    plan_limit: Option<i64>,
}

fn to_i64(value: u64) -> i64 {
    value.min(i64::MAX as u64) as i64
}

fn resource_from_key(key: &str) -> Option<EntitlementResource> {
    EntitlementResource::ALL
        .iter()
        .copied()
        .find(|resource| resource.key() == key)
}

fn find_active_contract(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Option<Uuid>,
) -> Result<Option<ContractIdentityRow>, EntitlementError> {
    diesel::sql_query(
        "SELECT br.id AS subscription_id, br.plan_key, br.description, \
                COALESCE(br.amount, 0)::text AS amount_text \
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
    .get_result::<ContractIdentityRow>(conn)
    .optional()
    .map_err(EntitlementError::from)
}

fn record_plan_review(
    conn: &mut PgConnection,
    org_id: Uuid,
    branch_id: Option<Uuid>,
    contract: &ContractIdentityRow,
    reason: &str,
) -> Result<(), EntitlementError> {
    diesel::sql_query(
        "INSERT INTO entitlement_plan_review \
         (org_id, branch_id, subscription_id, reason, description, amount, created_at) \
         VALUES ($1, $2, $3, $4, $5, $6::numeric, NOW()) \
         ON CONFLICT (subscription_id, reason) DO UPDATE SET \
             org_id = EXCLUDED.org_id, \
             branch_id = EXCLUDED.branch_id, \
             description = EXCLUDED.description, \
             amount = EXCLUDED.amount",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<Nullable<SqlUuid>, _>(branch_id)
    .bind::<SqlUuid, _>(contract.subscription_id)
    .bind::<Text, _>(reason)
    .bind::<Nullable<Text>, _>(contract.description.as_deref())
    .bind::<Nullable<Text>, _>(Some(contract.amount_text.as_str()))
    .execute(conn)?;
    Ok(())
}

fn record_overage(
    conn: &mut PgConnection,
    overage: &EntitlementOverage,
) -> Result<(), EntitlementError> {
    let plan_limit = overage.plan_limit.map(to_i64);
    diesel::sql_query(
        "INSERT INTO organization_entitlement_overages \
         (id, org_id, branch_id, plan_key, resource, used, plan_limit, status, detected_at, updated_at) \
         VALUES (gen_random_uuid(), $1, $2, $3, $4, $5, $6, 'grandfathered', NOW(), NOW()) \
         ON CONFLICT (org_id, resource) DO UPDATE SET \
             branch_id = EXCLUDED.branch_id, \
             plan_key = EXCLUDED.plan_key, \
             used = EXCLUDED.used, \
             plan_limit = EXCLUDED.plan_limit, \
             status = 'grandfathered', \
             updated_at = NOW()",
    )
    .bind::<SqlUuid, _>(overage.org_id)
    .bind::<Nullable<SqlUuid>, _>(overage.branch_id)
    .bind::<Text, _>(&overage.plan_id)
    .bind::<Text, _>(overage.resource.key())
    .bind::<BigInt, _>(to_i64(overage.used))
    .bind::<Nullable<BigInt>, _>(plan_limit)
    .execute(conn)?;
    Ok(())
}

fn clear_overage(
    conn: &mut PgConnection,
    org_id: Uuid,
    resource: EntitlementResource,
) -> Result<usize, EntitlementError> {
    let removed = diesel::sql_query(
        "DELETE FROM organization_entitlement_overages WHERE org_id = $1 AND resource = $2",
    )
    .bind::<SqlUuid, _>(org_id)
    .bind::<Text, _>(resource.key())
    .execute(conn)?;
    Ok(removed)
}

/// Recompute plan identity and over-limit usage for every organization and
/// persist the audit state idempotently.
pub fn reconcile_entitlements(
    conn: &mut PgConnection,
) -> Result<EntitlementReconciliationReport, EntitlementError> {
    let orgs = diesel::sql_query(
        "SELECT o.org_id AS org_id, \
                (SELECT b.id FROM branches b WHERE b.org_id = o.org_id \
                 ORDER BY b.is_active DESC, b.created_at ASC LIMIT 1) AS branch_id \
         FROM organizations o \
         WHERE o.org_id <> $1::uuid \
         ORDER BY o.org_id",
    )
    .bind::<Text, _>(NIL_ORG)
    .load::<OrgRow>(conn)?;

    let mut report = EntitlementReconciliationReport::default();

    for org in orgs {
        report.orgs_scanned += 1;
        let org_id = org.org_id;
        let branch_id = org.branch_id;

        let mut pinned = None;
        let plan_id = match find_active_contract(conn, org_id, branch_id)? {
            Some(contract) => {
                let input = crate::partner_quota::ContractResolutionInput {
                    contract_id: contract.subscription_id,
                    org_id,
                    branch_id,
                    plan_key: contract.plan_key.clone(),
                };
                let identity = match crate::partner_quota::resolve_partner_contract_with_conn(conn, &input) {
                    Ok(Some(pin)) => {
                        pinned = Some(pin.policy);
                        Ok(pin.plan_id)
                    }
                    Ok(None) => resolve_plan_key_for_contract(contract.plan_key.as_deref(), None, 0)
                        .map_err(|error| error.reason_key()),
                    Err(crate::partner_quota::PartnerQuotaError::Database(message)) => {
                        return Err(EntitlementError::Database(message));
                    }
                    Err(_) => Err("unverified_partner_quota"),
                };
                match identity {
                    Ok(plan_id) => {
                        let cleared = diesel::sql_query(
                            "DELETE FROM entitlement_plan_review WHERE subscription_id = $1",
                        )
                        .bind::<SqlUuid, _>(contract.subscription_id)
                        .execute(conn)?;
                        report.cleared_plan_reviews += cleared;
                        plan_id
                    }
                    Err(reason) => {
                        record_plan_review(conn, org_id, branch_id, &contract, reason)?;
                        report.plan_reviews.push(PlanReviewIssue {
                            org_id,
                            branch_id,
                            subscription_id: Some(contract.subscription_id),
                            reason: reason.to_string(),
                            description: contract.description,
                        });
                        continue;
                    }
                }
            }
            None => "free".to_string(),
        };

        for resource in EntitlementResource::ALL {
            let used = count_org_resource(conn, org_id, resource)?;
            let limit = match &pinned {
                Some(policy) => super::store::partner_resource_limit(policy, resource),
                None => limit_for_resource(&plan_id, resource)?,
            };
            if overage_excess(limit, used).is_some() {
                let plan_limit = match limit {
                    LimitValue::Limited(max) => Some(max),
                    LimitValue::Unlimited => None,
                };
                let overage = EntitlementOverage {
                    org_id,
                    branch_id,
                    plan_id: plan_id.clone(),
                    resource,
                    used,
                    plan_limit,
                };
                record_overage(conn, &overage)?;
                report.overages.push(overage);
            } else {
                report.cleared_overages += clear_overage(conn, org_id, resource)?;
            }
        }
    }

    Ok(report)
}

/// Pool wrapper for boot/admin reconciliation jobs. When overages or
/// unresolved plan reviews exist, the full operator report is logged so the
/// persisted list is visible without a separate admin route.
pub fn reconcile_entitlements_with_pool(
    pool: &botlib::db_pool::DbPool,
) -> Result<EntitlementReconciliationReport, EntitlementError> {
    let mut conn = pool
        .get()
        .map_err(|error| EntitlementError::Database(format!("DB pool error: {error}")))?;
    let report = reconcile_entitlements(&mut conn)?;
    if !report.overages.is_empty() || !report.plan_reviews.is_empty() {
        tracing::warn!(target: "entitlements", "{}", report.operator_report());
    }
    Ok(report)
}

/// Pool wrapper for the persisted grandfather list used by operator tooling.
pub fn list_entitlement_overages_with_pool(
    pool: &botlib::db_pool::DbPool,
) -> Result<Vec<EntitlementOverage>, EntitlementError> {
    let mut conn = pool
        .get()
        .map_err(|error| EntitlementError::Database(format!("DB pool error: {error}")))?;
    list_entitlement_overages(&mut conn)
}

/// Read the persisted grandfather list for reporting.
pub fn list_entitlement_overages(
    conn: &mut PgConnection,
) -> Result<Vec<EntitlementOverage>, EntitlementError> {
    let rows = diesel::sql_query(
        "SELECT org_id, branch_id, plan_key, resource, used, plan_limit \
         FROM organization_entitlement_overages \
         ORDER BY org_id, resource",
    )
    .load::<OverageRow>(conn)?;
    Ok(rows
        .into_iter()
        .filter_map(|row| {
            let resource = resource_from_key(&row.resource)?;
            Some(EntitlementOverage {
                org_id: row.org_id,
                branch_id: row.branch_id,
                plan_id: row.plan_key,
                resource,
                used: row.used.max(0) as u64,
                plan_limit: row.plan_limit.map(|value| value.max(0) as u64),
            })
        })
        .collect())
}
