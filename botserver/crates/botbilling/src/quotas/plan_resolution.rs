//! Resolve an organization's effective plan and quota limits (#4645).
//!
//! The platform plan catalog is the source of truth for limits. This module
//! maps the persisted plan id (`free`, `shared`, `private-cloud`) onto the
//! structured `QuotaLimits` consumed by `QuotaManager` so that enforcement uses
//! the same numbers the catalog advertises.

use super::*;

use crate::{default_product_config, LimitValue, PlanLimits, ProductConfig};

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

impl QuotaManager {
    /// Ensure an organization has quota state for its effective plan.
    ///
    /// Existing usage is kept; limits and plan id are refreshed so a plan
    /// change takes effect on the next request.
    pub async fn ensure_organization(&self, organization_id: Uuid, plan_id: Option<&str>) {
        let (key, limits) = resolve_plan(plan_id);
        let now = chrono::Utc::now();
        let mut cache = self.usage_cache.write().await;
        match cache.get_mut(&organization_id) {
            Some(quotas) => {
                quotas.plan_id = key;
                quotas.limits = limits;
            }
            None => {
                cache.insert(
                    organization_id,
                    OrganizationQuotas {
                        organization_id,
                        plan_id: key,
                        limits,
                        usage: QuotaUsage::default(),
                        period_start: now,
                        period_end: now + chrono::Duration::days(1),
                    },
                );
            }
        }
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
}
