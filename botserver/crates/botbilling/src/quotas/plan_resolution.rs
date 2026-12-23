//! Resolve an organization's effective plan and quota limits (#4645).
//!
//! The platform plan catalog is the source of truth for limits. This module
//! maps the persisted plan id (`free`, `shared`, `private-cloud`) onto the
//! structured `QuotaLimits` consumed by `QuotaManager` so that enforcement uses
//! the same numbers the catalog advertises.

use super::*;

use crate::plans::infer_plan_id_from_recurring;
use crate::{default_product_config, LimitValue, PlanLimits, ProductConfig};
use diesel::prelude::*;
use diesel::sql_types::{BigInt, Nullable, Text, Uuid as SqlUuid};

pub(crate) fn quota_db_error(context: &str, error: impl std::fmt::Display) -> BillingError {
    BillingError::InvalidOperation(format!("quota database {context}: {error}"))
}

/// Map a catalog `PlanLimits` onto the quota manager's `QuotaLimits`.
pub fn quota_limits_from_plan(limits: &PlanLimits) -> QuotaLimits {
    QuotaLimits {
        messages_per_day: limits.messages_per_day,
        storage_bytes: match limits.storage_mb {
            LimitValue::Unlimited => LimitValue::Unlimited,
            LimitValue::Limited(mb) => {
                LimitValue::Limited(mb.saturating_mul(1024).saturating_mul(1024))
            }
        },
        api_calls_per_day: limits.api_calls_per_day,
        bots: limits.bots,
        users: limits.users,
        kb_documents: limits.kb_documents,
        apps: limits.apps,
        emails_per_day: limits.emails_per_day,
        builds_per_day: limits.builds_per_day,
        uploads_per_hour: limits.uploads_per_hour,
    }
}

/// Normalize the plan id stored on a contract to a catalog key.
///
/// Legacy contracts may carry the display name ("Standard") or a provider
/// alias; unknown ids fall back to `free` so enforcement never becomes
/// unlimited by accident.
pub fn normalize_plan_id(plan_id: Option<&str>) -> String {
    match plan_id.map(|s| s.trim().to_ascii_lowercase()) {
        Some(id) if id == "shared" || id == "standard" || id == "standard-plan" => {
            "shared".to_string()
        }
        Some(id) if id == "private-cloud" || id == "private_cloud" || id == "private" => {
            "private-cloud".to_string()
        }
        _ => "free".to_string(),
    }
}

/// Build quota limits for an organization under the given plan id.
pub fn limits_for_plan(plan_id: &str) -> QuotaLimits {
    let config: ProductConfig = default_product_config();
    let key = normalize_plan_id(Some(plan_id));
    match config.plans.get(&key) {
        Some(plan) => quota_limits_from_plan(&plan.limits),
        None => match config.plans.get("free") {
            Some(plan) => quota_limits_from_plan(&plan.limits),
            None => default_free_limits(),
        },
    }
}

/// Fail-closed fallback when the plan catalog cannot be loaded: the Free tier.
///
/// No limits below are unlimited, so an enforcement failure restricts usage
/// rather than granting unlimited access.
fn default_free_limits() -> QuotaLimits {
    QuotaLimits {
        messages_per_day: LimitValue::Limited(10),
        storage_bytes: LimitValue::Limited(20 * 1024 * 1024),
        api_calls_per_day: LimitValue::Limited(100),
        bots: LimitValue::Limited(1),
        users: LimitValue::Limited(1),
        kb_documents: LimitValue::Limited(10),
        apps: LimitValue::Limited(1),
        emails_per_day: LimitValue::Limited(10),
        builds_per_day: LimitValue::Limited(5),
        uploads_per_hour: LimitValue::Limited(5),
    }
}

/// Resolve an organization's effective plan id and limits from the catalog.
pub fn resolve_plan(plan_id: Option<&str>) -> (String, QuotaLimits) {
    let key = normalize_plan_id(plan_id);
    (key.clone(), limits_for_plan(&key))
}

/// Recover the plan id from the persisted `billing_recurring` row.
pub fn plan_from_persisted_contract(description: Option<&str>, amount_minor: i64) -> String {
    let amount = amount_minor.max(0) as u64;
    infer_plan_id_from_recurring(description, amount)
}

/// Apply `billing_quota_settings` overrides on top of catalog plan limits.
///
/// Accepted keys match both the plan-catalog metric names and the legacy
/// dashboard short names. A negative value means unlimited (the catalog's
/// `Unlimited` representation); non-negative values replace the limit.
pub fn apply_quota_overrides(limits: &mut QuotaLimits, overrides: &HashMap<String, i64>) {
    for (raw_key, value) in overrides {
        let key = raw_key.trim().to_ascii_lowercase();
        let limit = if *value < 0 {
            LimitValue::Unlimited
        } else {
            LimitValue::Limited(*value as u64)
        };
        match key.as_str() {
            "messages" | "messages_today" | "messages_per_day" => {
                limits.messages_per_day = limit;
            }
            "api_calls" | "api_calls_today" | "api_calls_per_day" | "api" => {
                limits.api_calls_per_day = limit;
            }
            "storage_bytes" | "storage" => {
                limits.storage_bytes = limit;
            }
            "storage_mb" => {
                limits.storage_bytes = match limit {
                    LimitValue::Unlimited => LimitValue::Unlimited,
                    LimitValue::Limited(mb) => LimitValue::Limited(
                        mb.saturating_mul(1024)
                            .saturating_mul(1024),
                    ),
                };
            }
            "bots" | "bot" => {
                limits.bots = limit;
            }
            "users" | "team" | "team_members" => {
                limits.users = limit;
            }
            "kb_documents" | "kb" | "documents" => {
                limits.kb_documents = limit;
            }
            "apps" => {
                limits.apps = limit;
            }
            "emails_per_day" | "emails" | "mail" => {
                limits.emails_per_day = limit;
            }
            "builds_per_day" | "builds" => {
                limits.builds_per_day = limit;
            }
            "uploads_per_hour" | "uploads" => {
                limits.uploads_per_hour = limit;
            }
            _ => {}
        }
    }
}

#[derive(diesel::QueryableByName)]
struct QuotaSettingRow {
    #[diesel(sql_type = Text)]
    quota_key: String,
    #[diesel(sql_type = BigInt)]
    quota_limit: i64,
}

pub(super) fn load_quota_overrides(
    conn: &mut PgConnection,
    branch_id: Option<Uuid>,
) -> Result<HashMap<String, i64>, BillingError> {
    let Some(branch_id) = branch_id else {
        return Ok(HashMap::new());
    };
    let rows: Vec<QuotaSettingRow> = diesel::sql_query(
        "SELECT quota_key, quota_limit FROM billing_quota_settings WHERE branch_id = $1",
    )
    .bind::<SqlUuid, _>(branch_id)
    .load::<QuotaSettingRow>(conn)
    .map_err(|error| quota_db_error("load settings", error))?;
    Ok(rows
        .into_iter()
        .map(|row| (row.quota_key, row.quota_limit))
        .collect())
}

#[derive(diesel::QueryableByName)]
struct ContractQuotaRow {
    #[diesel(sql_type = Nullable<Text>)]
    description: Option<String>,
    #[diesel(sql_type = BigInt)]
    amount_minor: i64,
    #[diesel(sql_type = SqlUuid)]
    branch_id: Uuid,
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
}

#[derive(diesel::QueryableByName)]
struct BranchOrgRow {
    #[diesel(sql_type = SqlUuid)]
    org_id: Uuid,
}

#[derive(diesel::QueryableByName)]
struct BranchIdRow {
    #[diesel(sql_type = SqlUuid)]
    id: Uuid,
}

fn branch_org(conn: &mut PgConnection, branch_id: Uuid) -> Result<Option<Uuid>, BillingError> {
    diesel::sql_query("SELECT org_id FROM branches WHERE id = $1 LIMIT 1")
        .bind::<SqlUuid, _>(branch_id)
        .get_result::<BranchOrgRow>(conn)
        .optional()
        .map(|row| row.map(|r| r.org_id))
        .map_err(|error| quota_db_error("resolve branch org", error))
}

fn first_branch_for_org(
    conn: &mut PgConnection,
    org_id: Uuid,
) -> Result<Option<Uuid>, BillingError> {
    diesel::sql_query(
        "SELECT id FROM branches WHERE org_id = $1          ORDER BY is_active DESC, created_at ASC LIMIT 1",
    )
    .bind::<SqlUuid, _>(org_id)
    .get_result::<BranchIdRow>(conn)
    .optional()
    .map(|row| row.map(|r| r.id))
    .map_err(|error| quota_db_error("resolve org branch", error))
}

fn active_contract(
    conn: &mut PgConnection,
    org_id: Option<Uuid>,
    branch_id: Option<Uuid>,
) -> Result<Option<ContractQuotaRow>, BillingError> {
    diesel::sql_query(
        "SELECT br.description, COALESCE(br.amount, 0)::bigint AS amount_minor,                 br.branch_id, b.org_id          FROM billing_recurring br          JOIN branches b ON b.id = br.branch_id          WHERE br.status IN ('active', 'trialing')            AND (($1::uuid IS NOT NULL AND br.branch_id = $1)                 OR ($2::uuid IS NOT NULL AND b.org_id = $2))          ORDER BY CASE WHEN $1::uuid IS NOT NULL AND br.branch_id = $1 THEN 0 ELSE 1 END,                   br.updated_at DESC, br.created_at DESC          LIMIT 1",
    )
    .bind::<Nullable<SqlUuid>, _>(branch_id)
    .bind::<Nullable<SqlUuid>, _>(org_id)
    .get_result::<ContractQuotaRow>(conn)
    .optional()
    .map_err(|error| quota_db_error("resolve contract", error))
}

/// Resolve the organization's branch, persisted contract plan, catalog limits
/// and `billing_quota_settings` overrides. Missing contracts fall back to Free.
pub fn resolve_organization_scope_with_pool(
    pool: &DbPool,
    org_id: Option<Uuid>,
    branch_id: Option<Uuid>,
) -> Result<ResolvedQuotaScope, BillingError> {
    let mut conn = pool
        .get()
        .map_err(|error| quota_db_error("connection", error))?;
    let mut resolved_org = org_id.filter(|id| !id.is_nil());
    let mut resolved_branch = branch_id.filter(|id| !id.is_nil());

    if let Some(branch) = resolved_branch {
        if let Some(org) = branch_org(&mut conn, branch)? {
            resolved_org = Some(org);
        } else {
            resolved_branch = None;
        }
    }
    if resolved_branch.is_none() {
        if let Some(org) = resolved_org {
            resolved_branch = first_branch_for_org(&mut conn, org)?;
        }
    }

    let contract = active_contract(&mut conn, resolved_org, resolved_branch)?;
    let plan_raw = match &contract {
        Some(row) => {
            resolved_org = Some(row.org_id);
            if resolved_branch.is_none() {
                resolved_branch = Some(row.branch_id);
            }
            plan_from_persisted_contract(row.description.as_deref(), row.amount_minor)
        }
        None => "free".to_string(),
    };
    let org_id = resolved_org.ok_or(BillingError::SubscriptionNotFound)?;
    let (key, mut limits) = resolve_plan(Some(&plan_raw));
    let overrides = load_quota_overrides(&mut conn, resolved_branch)?;
    apply_quota_overrides(&mut limits, &overrides);

    Ok(ResolvedQuotaScope {
        org_id,
        branch_id: resolved_branch,
        plan_id: key,
        limits,
    })
}

impl QuotaManager {
    async fn store_scope(&self, scope: &ResolvedQuotaScope) {
        let now = chrono::Utc::now();
        {
            let mut cache = self.usage_cache.write().await;
            match cache.get_mut(&scope.org_id) {
                Some(quotas) => {
                    quotas.plan_id = scope.plan_id.clone();
                    quotas.limits = scope.limits.clone();
                }
                None => {
                    cache.insert(
                        scope.org_id,
                        OrganizationQuotas {
                            organization_id: scope.org_id,
                            plan_id: scope.plan_id.clone(),
                            limits: scope.limits.clone(),
                            usage: QuotaUsage::default(),
                            period_start: now,
                            period_end: now + chrono::Duration::days(1),
                        },
                    );
                }
            }
        }
        if let Some(branch_id) = scope.branch_id {
            self.branch_ids
                .write()
                .await
                .insert(scope.org_id, branch_id);
        }
    }

    /// Ensure an organization has quota state for its effective plan.
    ///
    /// Existing usage is kept; limits and plan id are refreshed so a plan
    /// change takes effect on the next request.
    pub async fn ensure_organization(&self, organization_id: Uuid, plan_id: Option<&str>) {
        let (key, limits) = resolve_plan(plan_id);
        let scope = ResolvedQuotaScope {
            org_id: organization_id,
            branch_id: None,
            plan_id: key,
            limits,
        };
        self.store_scope(&scope).await;
    }

    /// Resolve org/branch contract state from the database (when backed by a
    /// pool), apply overrides, and refresh the plan/limit metadata cache.
    pub async fn resolve_organization_scope(
        &self,
        org_id: Option<Uuid>,
        branch_id: Option<Uuid>,
    ) -> Result<ResolvedQuotaScope, BillingError> {
        if let Some(pool) = &self.db_pool {
            let scope = resolve_organization_scope_with_pool(pool, org_id, branch_id)?;
            self.store_scope(&scope).await;
            return Ok(scope);
        }
        let org_id = org_id.ok_or(BillingError::SubscriptionNotFound)?;
        let (key, limits) = resolve_plan(None);
        let scope = ResolvedQuotaScope {
            org_id,
            branch_id,
            plan_id: key,
            limits,
        };
        self.store_scope(&scope).await;
        Ok(scope)
    }

    /// Resolve the scope for a branch id (used by per-request handlers).
    pub async fn resolve_branch_scope(
        &self,
        branch_id: Uuid,
    ) -> Result<ResolvedQuotaScope, BillingError> {
        self.resolve_organization_scope(None, Some(branch_id)).await
    }

    /// Resolve a bot's branch/org and reserve `amount` for `metric`.
    ///
    /// Used by surfaces outside the HTTP middleware (e.g. each WebSocket chat
    /// turn) so a direct socket connection cannot bypass plan quotas.
    pub async fn admit_bot_metric(
        &self,
        bot_id: Uuid,
        metric: UsageMetric,
        amount: u64,
    ) -> Result<QuotaCheckResult, BillingError> {
        let pool = self
            .db_pool
            .as_ref()
            .ok_or(BillingError::SubscriptionNotFound)?;
        let mut conn = pool
            .get()
            .map_err(|error| quota_db_error("connection", error))?;
        #[derive(diesel::QueryableByName)]
        struct BotScopeRow {
            #[diesel(sql_type = SqlUuid)]
            org_id: Uuid,
            #[diesel(sql_type = SqlUuid)]
            branch_id: Uuid,
        }
        let row = diesel::sql_query(
            "SELECT b.org_id, b.branch_id FROM bots b              JOIN branches br ON br.id = b.branch_id              WHERE b.id = $1 LIMIT 1",
        )
        .bind::<SqlUuid, _>(bot_id)
        .get_result::<BotScopeRow>(&mut conn)
        .optional()
        .map_err(|error| quota_db_error("resolve bot scope", error))?
        .ok_or(BillingError::SubscriptionNotFound)?;
        drop(conn);
        let scope = self
            .resolve_organization_scope(Some(row.org_id), Some(row.branch_id))
            .await?;
        self.increment_usage(scope.org_id, metric, amount).await
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn free_plan_uses_catalog_limits() {
        let limits = limits_for_plan("free");
        assert_eq!(limits.messages_per_day, LimitValue::Limited(10));
        assert_eq!(limits.api_calls_per_day, LimitValue::Limited(100));
        assert_eq!(limits.bots, LimitValue::Limited(1));
        assert_eq!(
            limits.storage_bytes,
            LimitValue::Limited(20 * 1024 * 1024)
        );
    }

    #[test]
    fn standard_plan_maps_shared() {
        let (key, limits) = resolve_plan(Some("Standard"));
        assert_eq!(key, "shared");
        assert_eq!(limits.messages_per_day, LimitValue::Unlimited);
        assert_eq!(
            limits.storage_bytes,
            LimitValue::Limited(50 * 1024 * 1024 * 1024)
        );
    }

    #[test]
    fn unknown_plan_fails_closed_to_free() {
        let (key, limits) = resolve_plan(Some("does-not-exist"));
        assert_eq!(key, "free");
        assert_eq!(limits.messages_per_day, LimitValue::Limited(10));
    }

    #[test]
    fn persisted_contract_plan_is_inferred_from_description_and_amount() {
        assert_eq!(plan_from_persisted_contract(Some("GBO Free Service"), 0), "free");
        assert_eq!(
            plan_from_persisted_contract(Some("GBO Standard Service"), 39900),
            "shared"
        );
        assert_eq!(
            plan_from_persisted_contract(Some("GBO Private Cloud Service"), 0),
            "private-cloud"
        );
        assert_eq!(plan_from_persisted_contract(None, 0), "free");
        assert_eq!(plan_from_persisted_contract(None, 399), "shared");
    }

    #[tokio::test]
    async fn persistent_admission_without_database_fails_closed() {
        let manager = QuotaManager::new();
        let result = manager
            .admit_bot_metric(Uuid::new_v4(), UsageMetric::Messages, 1)
            .await;
        assert!(result.is_err(), "missing durable counter must fail closed");
    }

    #[test]
    fn quota_setting_overrides_replace_catalog_limits_and_support_unlimited() {
        let mut limits = limits_for_plan("free");
        let overrides = HashMap::from([
            ("messages".to_string(), 25_i64),
            ("api_calls_per_day".to_string(), 250_i64),
            ("bots".to_string(), 3_i64),
            ("users".to_string(), 4_i64),
            ("kb_documents".to_string(), 30_i64),
            ("storage_mb".to_string(), 64_i64),
            ("uploads_per_hour".to_string(), -1_i64),
        ]);
        apply_quota_overrides(&mut limits, &overrides);
        assert_eq!(limits.messages_per_day, LimitValue::Limited(25));
        assert_eq!(limits.api_calls_per_day, LimitValue::Limited(250));
        assert_eq!(limits.bots, LimitValue::Limited(3));
        assert_eq!(limits.users, LimitValue::Limited(4));
        assert_eq!(limits.kb_documents, LimitValue::Limited(30));
        assert_eq!(limits.storage_bytes, LimitValue::Limited(64 * 1024 * 1024));
        assert_eq!(limits.uploads_per_hour, LimitValue::Unlimited);
        // Untouched metrics keep the catalog value.
        assert_eq!(limits.emails_per_day, LimitValue::Limited(10));
    }
}
