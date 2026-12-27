//! Structured partner plan quota policy schema (#4655).
//!
//! Shared by platform plans, partner offer revisions and runtime quota
//! resolution. All numeric limits use `LimitValue` so platform catalog plans
//! and partner-defined policies serialize through the same shape.

use crate::{LimitValue, PlanLimits, UsageMetric};
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const PARTNER_QUOTA_SCHEMA_VERSION: u16 = 1;
pub const PARTNER_PLAN_PREFIX: &str = "partner:";

/// Reset cadence of a quota policy. Daily/hourly metrics default to UTC;
/// `timezone` records the workspace-local calendar the policy expects.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ResetPeriod {
    Hourly,
    Daily,
    Monthly,
    BillingCycle,
}

impl ResetPeriod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Hourly => "hourly",
            Self::Daily => "daily",
            Self::Monthly => "monthly",
            Self::BillingCycle => "billing_cycle",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct ResetSchedule {
    pub period: ResetPeriod,
    pub timezone: String,
}

impl Default for ResetSchedule {
    fn default() -> Self {
        Self {
            period: ResetPeriod::Daily,
            timezone: "UTC".to_string(),
        }
    }
}

impl ResetSchedule {
    pub fn validate(&self) -> Result<(), PartnerQuotaError> {
        let timezone = self.timezone.trim();
        if timezone.is_empty()
            || timezone.len() > 64
            || !timezone
                .chars()
                .all(|ch| ch.is_ascii_alphanumeric() || matches!(ch, '_' | '-' | '/' | '+'))
            || timezone.starts_with('/')
            || timezone.ends_with('/')
            || timezone.contains("//")
        {
            return Err(PartnerQuotaError::InvalidTimezone(self.timezone.clone()));
        }
        Ok(())
    }
}

/// Complete structured quota policy for a platform plan or partner offer.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct QuotaPolicy {
    #[serde(default = "default_schema_version")]
    pub schema_version: u16,
    pub storage_bytes: LimitValue,
    pub bots: LimitValue,
    pub users: LimitValue,
    pub apps: LimitValue,
    pub kb_documents: LimitValue,
    pub messages_per_day: LimitValue,
    pub api_calls_per_day: LimitValue,
    pub emails_per_day: LimitValue,
    pub builds_per_day: LimitValue,
    pub uploads_per_hour: LimitValue,
    pub llm_tokens_per_day: LimitValue,
    pub llm_tokens_per_month: LimitValue,
    pub llm_spend_micros_per_day: LimitValue,
    pub llm_spend_micros_per_month: LimitValue,
    pub throughput_per_minute: LimitValue,
    pub concurrency: LimitValue,
    #[serde(default)]
    pub reset: ResetSchedule,
}

fn default_schema_version() -> u16 {
    PARTNER_QUOTA_SCHEMA_VERSION
}

impl QuotaPolicy {
    /// Convert a platform catalog plan into the shared structured schema.
    pub fn from_plan_limits(limits: &PlanLimits) -> Self {
        Self {
            schema_version: PARTNER_QUOTA_SCHEMA_VERSION,
            storage_bytes: match limits.storage_mb {
                LimitValue::Unlimited => LimitValue::Unlimited,
                LimitValue::Limited(mb) => LimitValue::Limited(
                    mb.saturating_mul(1024).saturating_mul(1024),
                ),
            },
            bots: limits.bots,
            users: limits.users,
            apps: limits.apps,
            kb_documents: limits.kb_documents,
            messages_per_day: limits.messages_per_day,
            api_calls_per_day: limits.api_calls_per_day,
            emails_per_day: limits.emails_per_day,
            builds_per_day: limits.builds_per_day,
            uploads_per_hour: limits.uploads_per_hour,
            llm_tokens_per_day: limits.llm_tokens_per_day,
            llm_tokens_per_month: limits.llm_tokens_per_month,
            llm_spend_micros_per_day: limits.llm_spend_micros_per_day,
            llm_spend_micros_per_month: limits.llm_spend_micros_per_month,
            throughput_per_minute: LimitValue::Unlimited,
            concurrency: LimitValue::Unlimited,
            reset: ResetSchedule::default(),
        }
    }

    /// Convert the policy into the runtime quota middleware shape.
    pub fn to_quota_limits(&self) -> crate::quotas::QuotaLimits {
        crate::quotas::QuotaLimits {
            messages_per_day: self.messages_per_day,
            storage_bytes: self.storage_bytes,
            api_calls_per_day: self.api_calls_per_day,
            bots: self.bots,
            users: self.users,
            kb_documents: self.kb_documents,
            apps: self.apps,
            emails_per_day: self.emails_per_day,
            builds_per_day: self.builds_per_day,
            uploads_per_hour: self.uploads_per_hour,
        }
    }

    pub fn limit_for_metric(&self, metric: UsageMetric) -> LimitValue {
        match metric {
            UsageMetric::Messages => self.messages_per_day,
            UsageMetric::StorageBytes => self.storage_bytes,
            UsageMetric::ApiCalls => self.api_calls_per_day,
            UsageMetric::Bots => self.bots,
            UsageMetric::Users => self.users,
            UsageMetric::KbDocuments => self.kb_documents,
            UsageMetric::Apps => self.apps,
            UsageMetric::EmailsPerDay => self.emails_per_day,
            UsageMetric::BuildsPerDay => self.builds_per_day,
            UsageMetric::UploadsPerHour => self.uploads_per_hour,
        }
    }

    pub fn validate(&self) -> Result<(), PartnerQuotaError> {
        if self.schema_version != PARTNER_QUOTA_SCHEMA_VERSION {
            return Err(PartnerQuotaError::InvalidSchemaVersion {
                expected: PARTNER_QUOTA_SCHEMA_VERSION,
                actual: self.schema_version,
            });
        }
        self.reset.validate()
    }
}

/// Operator approval that lets a partner policy use a higher finite ceiling
/// tier. Self-service partner requests never carry this object.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OperatorOverride {
    pub approved_by: String,
    pub reason: String,
    pub tier: String,
    pub approved_at: DateTime<Utc>,
}

impl OperatorOverride {
    pub fn validate(&self) -> Result<(), PartnerQuotaError> {
        if self.approved_by.trim().is_empty() {
            return Err(PartnerQuotaError::InvalidOperatorOverride(
                "approved_by is required".to_string(),
            ));
        }
        if self.reason.trim().chars().count() < 4 {
            return Err(PartnerQuotaError::InvalidOperatorOverride(
                "a reason of at least 4 characters is required".to_string(),
            ));
        }
        if self.tier.trim().is_empty() {
            return Err(PartnerQuotaError::InvalidOperatorOverride(
                "tier is required".to_string(),
            ));
        }
        Ok(())
    }
}

/// Immutable quota policy snapshot pinned to one offer revision.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct OfferRevisionQuotaSnapshot {
    pub schema_version: u16,
    pub provider_org_id: Uuid,
    pub provider_branch_id: Uuid,
    pub offer_id: Uuid,
    pub offer_revision: u64,
    pub plan: String,
    pub policy: QuotaPolicy,
    pub policy_sha256: String,
    #[serde(default)]
    pub published_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub operator_override: Option<OperatorOverride>,
}

impl OfferRevisionQuotaSnapshot {
    pub fn validate_shape(&self) -> Result<(), PartnerQuotaError> {
        if self.schema_version != PARTNER_QUOTA_SCHEMA_VERSION {
            return Err(PartnerQuotaError::InvalidSchemaVersion {
                expected: PARTNER_QUOTA_SCHEMA_VERSION,
                actual: self.schema_version,
            });
        }
        if self.provider_org_id.is_nil() {
            return Err(PartnerQuotaError::InvalidProviderScope(
                "provider_org_id must not be nil".to_string(),
            ));
        }
        if self.provider_branch_id.is_nil() {
            return Err(PartnerQuotaError::InvalidProviderScope(
                "provider_branch_id must not be nil".to_string(),
            ));
        }
        if self.offer_id.is_nil() {
            return Err(PartnerQuotaError::InvalidProviderScope(
                "offer_id must not be nil".to_string(),
            ));
        }
        if self.offer_revision == 0 {
            return Err(PartnerQuotaError::InvalidOfferRevision(
                "offer_revision must be positive".to_string(),
            ));
        }
        validate_offer_plan_slug(&self.plan)?;
        self.policy.validate()?;
        if let Some(operator_override) = &self.operator_override {
            operator_override.validate()?;
        }
        Ok(())
    }
}

pub fn validate_offer_plan_slug(plan: &str) -> Result<(), PartnerQuotaError> {
    let trimmed = plan.trim();
    if trimmed.is_empty()
        || trimmed.len() > 120
        || trimmed.contains("--")
        || trimmed.starts_with('-')
        || trimmed.ends_with('-')
        || !trimmed
            .chars()
            .all(|ch| ch.is_ascii_lowercase() || ch.is_ascii_digit() || ch == '-')
    {
        return Err(PartnerQuotaError::InvalidOfferPlan(plan.to_string()));
    }
    Ok(())
}

/// Persistable plan key for a partner contract. It fits `billing_recurring.plan_key`.
pub fn encode_partner_plan_key(offer_id: Uuid, offer_revision: u64) -> String {
    format!("{PARTNER_PLAN_PREFIX}{offer_id}:{offer_revision}")
}

pub fn decode_partner_plan_key(raw: &str) -> Option<(Uuid, u64)> {
    let trimmed = raw.trim();
    let rest = trimmed.strip_prefix(PARTNER_PLAN_PREFIX)?;
    let mut parts = rest.split(':');
    let offer_id = parts.next()?;
    let revision = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    let offer_id = Uuid::parse_str(offer_id).ok()?;
    let revision = revision.parse::<u64>().ok()?;
    if offer_id.is_nil() || revision == 0 {
        return None;
    }
    Some((offer_id, revision))
}

pub fn is_partner_plan_key(raw: Option<&str>) -> bool {
    raw.is_some_and(|value| value.trim().starts_with(PARTNER_PLAN_PREFIX))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PartnerQuotaError {
    Serialization(String),
    Database(String),
    InvalidSchemaVersion { expected: u16, actual: u16 },
    InvalidTimezone(String),
    InvalidOfferPlan(String),
    InvalidOfferRevision(String),
    InvalidProviderScope(String),
    InvalidRequirements(String),
    InvalidOperatorOverride(String),
    InvalidOverrideTier(String),
    CeilingExceeded {
        field: &'static str,
        requested: LimitValue,
        ceiling: LimitValue,
    },
    CrossProviderPolicy { expected: Uuid, actual: Uuid },
    CrossBranchPolicy { expected: Uuid, actual: Uuid },
    ContractScopeMismatch,
    ContractProviderMissing,
    UnknownPlan(String),
    AmbiguousPolicy(String),
    OfferRevisionNotFound {
        provider_org_id: Uuid,
        offer_id: Uuid,
        revision: u64,
    },
    OfferRevisionConflict {
        provider_org_id: Uuid,
        offer_id: Uuid,
        revision: u64,
    },
    PinnedSnapshotMissing(Uuid),
    PinnedSnapshotConflict(Uuid),
    SnapshotHashMismatch,
}

impl std::fmt::Display for PartnerQuotaError {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Serialization(message) => write!(formatter, "partner quota serialization: {message}"),
            Self::Database(message) => write!(formatter, "partner quota database: {message}"),
            Self::InvalidSchemaVersion { expected, actual } => write!(
                formatter,
                "unsupported partner quota schema version {actual}; expected {expected}"
            ),
            Self::InvalidTimezone(zone) => write!(formatter, "invalid quota reset timezone '{zone}'"),
            Self::InvalidOfferPlan(plan) => write!(formatter, "invalid partner offer plan '{plan}'"),
            Self::InvalidOfferRevision(message) => write!(formatter, "invalid offer revision: {message}"),
            Self::InvalidProviderScope(message) => write!(formatter, "invalid partner scope: {message}"),
            Self::InvalidRequirements(message) => write!(formatter, "invalid partner requirements: {message}"),
            Self::InvalidOperatorOverride(message) => write!(formatter, "invalid operator override: {message}"),
            Self::InvalidOverrideTier(tier) => write!(formatter, "unknown operator override tier '{tier}'"),
            Self::CeilingExceeded { field, requested, ceiling } => write!(
                formatter,
                "partner quota {field} requests {requested:?} above the platform safety ceiling {ceiling:?}"
            ),
            Self::CrossProviderPolicy { expected, actual } => write!(
                formatter,
                "partner quota policy belongs to provider {actual}, not {expected}"
            ),
            Self::CrossBranchPolicy { expected, actual } => write!(
                formatter,
                "partner quota policy belongs to branch {actual}, not {expected}"
            ),
            Self::ContractScopeMismatch => write!(
                formatter,
                "contract customer organization/branch does not match the requested organization"
            ),
            Self::ContractProviderMissing => write!(
                formatter,
                "partner contract has no scoped provider organization"
            ),
            Self::UnknownPlan(plan) => write!(formatter, "unknown or ambiguous quota plan '{plan}'"),
            Self::AmbiguousPolicy(message) => write!(formatter, "ambiguous partner quota policy: {message}"),
            Self::OfferRevisionNotFound { provider_org_id, offer_id, revision } => write!(
                formatter,
                "offer revision {offer_id}@{revision} was not found for provider {provider_org_id}"
            ),
            Self::OfferRevisionConflict { provider_org_id, offer_id, revision } => write!(
                formatter,
                "offer revision {offer_id}@{revision} for provider {provider_org_id} is immutable"
            ),
            Self::PinnedSnapshotMissing(contract_id) => write!(
                formatter,
                "contract {contract_id} references a partner plan but has no pinned quota snapshot"
            ),
            Self::PinnedSnapshotConflict(contract_id) => write!(
                formatter,
                "contract {contract_id} already has a different pinned quota snapshot"
            ),
            Self::SnapshotHashMismatch => write!(
                formatter,
                "partner quota policy snapshot hash does not match its policy"
            ),
        }
    }
}

impl std::error::Error for PartnerQuotaError {}

impl From<serde_json::Error> for PartnerQuotaError {
    fn from(error: serde_json::Error) -> Self {
        Self::Serialization(error.to_string())
    }
}
