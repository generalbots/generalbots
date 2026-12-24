use crate::plans::canonical_plan_id;
use crate::{default_product_config, LimitValue, PlanLimits};
use std::fmt;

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
