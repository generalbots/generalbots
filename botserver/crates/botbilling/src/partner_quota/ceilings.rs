//! Platform safety ceilings applied to partner-defined quota policies (#4655).
//!
//! Platform catalog plans remain unchanged, while partner policies must fit
//! inside finite ceilings. An operator-approved tier raises the ceiling to a
//! still-finite platform tier; runtime enforcement always clamps to the
//! effective tier so no partner offer can become unbounded.

use crate::LimitValue;

use super::types::{
    OperatorOverride, PartnerQuotaError, QuotaPolicy, ResetSchedule,
    PARTNER_QUOTA_SCHEMA_VERSION,
};

const GIB: u64 = 1024 * 1024 * 1024;
const TIB: u64 = GIB * 1024;

#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(deny_unknown_fields)]
pub struct PlatformCeilings {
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
}

impl Default for PlatformCeilings {
    fn default() -> Self {
        Self {
            storage_bytes: LimitValue::Limited(TIB),
            bots: LimitValue::Limited(10_000),
            users: LimitValue::Limited(100_000),
            apps: LimitValue::Limited(10_000),
            kb_documents: LimitValue::Limited(1_000_000),
            messages_per_day: LimitValue::Limited(10_000_000),
            api_calls_per_day: LimitValue::Limited(100_000_000),
            emails_per_day: LimitValue::Limited(1_000_000),
            builds_per_day: LimitValue::Limited(100_000),
            uploads_per_hour: LimitValue::Limited(1_000_000),
            llm_tokens_per_day: LimitValue::Limited(5_000_000_000),
            llm_tokens_per_month: LimitValue::Limited(100_000_000_000),
            llm_spend_micros_per_day: LimitValue::Limited(10_000_000_000),
            llm_spend_micros_per_month: LimitValue::Limited(100_000_000_000),
            throughput_per_minute: LimitValue::Limited(10_000),
            concurrency: LimitValue::Limited(1_000),
        }
    }
}

fn raised(limit: LimitValue, factor: u64) -> LimitValue {
    match limit {
        LimitValue::Limited(value) => LimitValue::Limited(value.saturating_mul(factor)),
        LimitValue::Unlimited => LimitValue::Limited(u64::MAX),
    }
}

impl PlatformCeilings {
    pub fn for_tier(tier: &str) -> Result<Self, PartnerQuotaError> {
        match tier.trim().to_ascii_lowercase().as_str() {
            "" | "standard" | "default" | "platform" => Ok(Self::default()),
            "enterprise" | "operator" => Ok(Self::enterprise()),
            other => Err(PartnerQuotaError::InvalidOverrideTier(other.to_string())),
        }
    }

    pub fn enterprise() -> Self {
        let base = Self::default();
        Self {
            storage_bytes: raised(base.storage_bytes, 4),
            bots: raised(base.bots, 2),
            users: raised(base.users, 2),
            apps: raised(base.apps, 2),
            kb_documents: raised(base.kb_documents, 2),
            messages_per_day: raised(base.messages_per_day, 2),
            api_calls_per_day: raised(base.api_calls_per_day, 2),
            emails_per_day: raised(base.emails_per_day, 2),
            builds_per_day: raised(base.builds_per_day, 2),
            uploads_per_hour: raised(base.uploads_per_hour, 2),
            llm_tokens_per_day: raised(base.llm_tokens_per_day, 2),
            llm_tokens_per_month: raised(base.llm_tokens_per_month, 2),
            llm_spend_micros_per_day: raised(base.llm_spend_micros_per_day, 2),
            llm_spend_micros_per_month: raised(base.llm_spend_micros_per_month, 2),
            throughput_per_minute: raised(base.throughput_per_minute, 2),
            concurrency: raised(base.concurrency, 2),
        }
    }

    fn check_field(
        field: &'static str,
        requested: LimitValue,
        ceiling: LimitValue,
    ) -> Result<(), PartnerQuotaError> {
        let exceeded = match (requested, ceiling) {
            (LimitValue::Unlimited, LimitValue::Limited(_)) => true,
            (LimitValue::Limited(value), LimitValue::Limited(max)) => value > max,
            (LimitValue::Limited(_), LimitValue::Unlimited) => false,
            (LimitValue::Unlimited, LimitValue::Unlimited) => false,
        };
        if exceeded {
            return Err(PartnerQuotaError::CeilingExceeded {
                field,
                requested,
                ceiling,
            });
        }
        Ok(())
    }

    pub fn check_policy(&self, policy: &QuotaPolicy) -> Result<(), PartnerQuotaError> {
        Self::check_field("storage_bytes", policy.storage_bytes, self.storage_bytes)?;
        Self::check_field("bots", policy.bots, self.bots)?;
        Self::check_field("users", policy.users, self.users)?;
        Self::check_field("apps", policy.apps, self.apps)?;
        Self::check_field("kb_documents", policy.kb_documents, self.kb_documents)?;
        Self::check_field(
            "messages_per_day",
            policy.messages_per_day,
            self.messages_per_day,
        )?;
        Self::check_field(
            "api_calls_per_day",
            policy.api_calls_per_day,
            self.api_calls_per_day,
        )?;
        Self::check_field("emails_per_day", policy.emails_per_day, self.emails_per_day)?;
        Self::check_field("builds_per_day", policy.builds_per_day, self.builds_per_day)?;
        Self::check_field(
            "uploads_per_hour",
            policy.uploads_per_hour,
            self.uploads_per_hour,
        )?;
        Self::check_field(
            "llm_tokens_per_day",
            policy.llm_tokens_per_day,
            self.llm_tokens_per_day,
        )?;
        Self::check_field(
            "llm_tokens_per_month",
            policy.llm_tokens_per_month,
            self.llm_tokens_per_month,
        )?;
        Self::check_field(
            "llm_spend_micros_per_day",
            policy.llm_spend_micros_per_day,
            self.llm_spend_micros_per_day,
        )?;
        Self::check_field(
            "llm_spend_micros_per_month",
            policy.llm_spend_micros_per_month,
            self.llm_spend_micros_per_month,
        )?;
        Self::check_field(
            "throughput_per_minute",
            policy.throughput_per_minute,
            self.throughput_per_minute,
        )?;
        Self::check_field("concurrency", policy.concurrency, self.concurrency)
    }

    fn clamp_field(requested: LimitValue, ceiling: LimitValue) -> LimitValue {
        match (requested, ceiling) {
            (LimitValue::Unlimited, LimitValue::Limited(max)) => LimitValue::Limited(max),
            (LimitValue::Limited(value), LimitValue::Limited(max)) => {
                LimitValue::Limited(value.min(max))
            }
            (LimitValue::Limited(value), LimitValue::Unlimited) => LimitValue::Limited(value),
            (LimitValue::Unlimited, LimitValue::Unlimited) => LimitValue::Unlimited,
        }
    }

    pub fn clamp_policy(&self, policy: &QuotaPolicy) -> QuotaPolicy {
        QuotaPolicy {
            schema_version: PARTNER_QUOTA_SCHEMA_VERSION,
            storage_bytes: Self::clamp_field(policy.storage_bytes, self.storage_bytes),
            bots: Self::clamp_field(policy.bots, self.bots),
            users: Self::clamp_field(policy.users, self.users),
            apps: Self::clamp_field(policy.apps, self.apps),
            kb_documents: Self::clamp_field(policy.kb_documents, self.kb_documents),
            messages_per_day: Self::clamp_field(policy.messages_per_day, self.messages_per_day),
            api_calls_per_day: Self::clamp_field(
                policy.api_calls_per_day,
                self.api_calls_per_day,
            ),
            emails_per_day: Self::clamp_field(policy.emails_per_day, self.emails_per_day),
            builds_per_day: Self::clamp_field(policy.builds_per_day, self.builds_per_day),
            uploads_per_hour: Self::clamp_field(policy.uploads_per_hour, self.uploads_per_hour),
            llm_tokens_per_day: Self::clamp_field(
                policy.llm_tokens_per_day,
                self.llm_tokens_per_day,
            ),
            llm_tokens_per_month: Self::clamp_field(
                policy.llm_tokens_per_month,
                self.llm_tokens_per_month,
            ),
            llm_spend_micros_per_day: Self::clamp_field(
                policy.llm_spend_micros_per_day,
                self.llm_spend_micros_per_day,
            ),
            llm_spend_micros_per_month: Self::clamp_field(
                policy.llm_spend_micros_per_month,
                self.llm_spend_micros_per_month,
            ),
            throughput_per_minute: Self::clamp_field(
                policy.throughput_per_minute,
                self.throughput_per_minute,
            ),
            concurrency: Self::clamp_field(policy.concurrency, self.concurrency),
            reset: ResetSchedule {
                period: policy.reset.period,
                timezone: policy.reset.timezone.clone(),
            },
        }
    }
}

/// Validate a partner policy and return the finite ceilings that govern it.
pub fn validate_partner_policy(
    policy: &QuotaPolicy,
    operator_override: Option<&OperatorOverride>,
) -> Result<PlatformCeilings, PartnerQuotaError> {
    policy.validate()?;
    let ceilings = match operator_override {
        Some(approval) => {
            approval.validate()?;
            PlatformCeilings::for_tier(&approval.tier)?
        }
        None => PlatformCeilings::default(),
    };
    ceilings.check_policy(policy)?;
    Ok(ceilings)
}

/// Validate and return the effective policy clamped to its ceiling tier.
pub fn enforce_partner_policy(
    policy: &QuotaPolicy,
    operator_override: Option<&OperatorOverride>,
) -> Result<QuotaPolicy, PartnerQuotaError> {
    let ceilings = validate_partner_policy(policy, operator_override)?;
    Ok(ceilings.clamp_policy(policy))
}
