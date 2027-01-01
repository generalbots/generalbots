use crate::plans::canonical_plan_id;
use crate::{default_product_config, LimitValue, PlanLimits};
use serde::Serialize;
use std::fmt;

pub const FREE_PLAN_KEY: &str = "free";
pub const STANDARD_PLAN_KEY: &str = "shared";
pub const PRIVATE_CLOUD_PLAN_KEY: &str = "private-cloud";
pub const UPGRADE_PLAN_KEY: &str = "shared";
pub const UPGRADE_URL: &str = "/cloud/plans?plan=shared";

/// Resource families governed by organization plan limits.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum EntitlementResource {
    Bots,
    Users,
    Workspaces,
    Apps,
    KbDocuments,
}

impl EntitlementResource {
    /// Every governed resource family, in stable audit order.
    pub const ALL: [Self; 5] = [
        Self::Bots,
        Self::Users,
        Self::Workspaces,
        Self::Apps,
        Self::KbDocuments,
    ];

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
}

impl PlanIdentityError {
    /// Stable audit/review reason persisted in `entitlement_plan_review`.
    pub fn reason_key(&self) -> &'static str {
        match self {
            Self::MissingPlanKey => "missing_plan_key",
            Self::UnknownPlanKey(_) => "unknown_plan_key",
        }
    }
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
        }
    }
}

impl std::error::Error for PlanIdentityError {}

/// Pure plan identity resolution for a persisted recurring contract.
///
/// Plan identity comes only from the explicit `plan_key` column. Free-text
/// descriptions and amounts are accepted in the signature for existing
/// callers but are deliberately ignored so they cannot spoof or perturb the
/// effective plan. Missing or unknown keys are rejected (fail closed).
pub fn resolve_plan_key_for_contract(
    plan_key: Option<&str>,
    _description: Option<&str>,
    _amount_minor: i64,
) -> Result<String, PlanIdentityError> {
    let raw = plan_key
        .map(str::trim)
        .filter(|value| !value.is_empty())
        .ok_or(PlanIdentityError::MissingPlanKey)?;
    canonical_plan_id(raw)
        .map(str::to_string)
        .ok_or_else(|| PlanIdentityError::UnknownPlanKey(raw.to_string()))
}

/// Returns the excess units when committed usage is strictly above a finite
/// plan limit. Exactly at the cap is not an overage; unlimited never is.
pub fn overage_excess(limit: LimitValue, used: u64) -> Option<u64> {
    match limit {
        LimitValue::Limited(max) if used > max => Some(used - max),
        LimitValue::Limited(_) | LimitValue::Unlimited => None,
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
    Ok(evaluate_entitlement_with_limit(key, resource, current, pending, limit))
}

/// Evaluate against a previously resolved limit, including a pinned partner
/// contract policy. The caller is responsible for resolving and validating
/// the contract scope before supplying the limit.
pub(super) fn evaluate_entitlement_with_limit(
    plan_id: impl Into<String>,
    resource: EntitlementResource,
    current: u64,
    pending: u64,
    limit: LimitValue,
) -> EntitlementDecision {
    let key = plan_id.into();
    let occupied = current.saturating_add(pending);
    match limit {
        LimitValue::Unlimited => EntitlementDecision {
            plan_id: key,
            resource,
            limit: None,
            current,
            pending,
            remaining: None,
            allowed: true,
        },
        LimitValue::Limited(max) => EntitlementDecision {
            plan_id: key,
            resource,
            limit: Some(max),
            current,
            pending,
            remaining: Some(max.saturating_sub(occupied)),
            allowed: occupied < max,
        },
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
