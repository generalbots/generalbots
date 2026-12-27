//! Pure LLM allowance policy and reservation arithmetic.
//!
//! Plan limits live in `default_product_config`; this module turns them into a
//! testable decision without a database. The durable SQL ledger in `store.rs`
//! applies the same decision under a per-organization `FOR UPDATE` lock so
//! concurrent turns cannot overspend a cap.

use crate::{default_product_config, LimitValue, PlanLimits};
use serde::{Deserialize, Serialize};

/// Free-plan platform-funded LLM allowance. Free is deliberately bounded;
/// BYOK and user-linked subscription calls never consume it.
pub const FREE_LLM_TOKENS_PER_DAY: u64 = 50_000;
pub const FREE_LLM_TOKENS_PER_MONTH: u64 = 500_000;
/// Spend ceilings are stored in micros of USD ($0.20/day, $2.00/month).
pub const FREE_LLM_SPEND_MICROS_PER_DAY: u64 = 200_000;
pub const FREE_LLM_SPEND_MICROS_PER_MONTH: u64 = 2_000_000;

/// Standard (`shared`) has no platform allowance for BYOK calls (they bypass
/// it), but its fallback platform/keyless capacity is explicitly bounded too.
pub const STANDARD_LLM_TOKENS_PER_DAY: u64 = 200_000;
pub const STANDARD_LLM_TOKENS_PER_MONTH: u64 = 2_000_000;
pub const STANDARD_LLM_SPEND_MICROS_PER_DAY: u64 = 1_000_000;
pub const STANDARD_LLM_SPEND_MICROS_PER_MONTH: u64 = 10_000_000;

/// Output tokens reserved for a turn before the provider reports actual usage.
/// A conservative reservation makes concurrent turns wait/refuse instead of
/// racing past the cap; settlement releases the unused part.
pub const DEFAULT_RESERVED_OUTPUT_TOKENS: u64 = 4_096;
/// Largest safe ledger quantity (mirrors the persistent meter ceiling).
pub const MAX_LLM_UNITS: u64 = 999_999_999_999;
/// Alert thresholds for runaway platform spend.
pub const ALERT_WARNING_PERCENT: u64 = 80;
pub const ALERT_CRITICAL_PERCENT: u64 = 95;

/// Effective LLM allowances for one plan.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub struct LlmAllowance {
    pub tokens_per_day: LimitValue,
    pub tokens_per_month: LimitValue,
    pub spend_micros_per_day: LimitValue,
    pub spend_micros_per_month: LimitValue,
}

impl LlmAllowance {
    pub fn from_plan_limits(limits: &PlanLimits) -> Self {
        Self {
            tokens_per_day: limits.llm_tokens_per_day,
            tokens_per_month: limits.llm_tokens_per_month,
            spend_micros_per_day: limits.llm_spend_micros_per_day,
            spend_micros_per_month: limits.llm_spend_micros_per_month,
        }
    }

    pub fn free() -> Self {
        Self {
            tokens_per_day: LimitValue::Limited(FREE_LLM_TOKENS_PER_DAY),
            tokens_per_month: LimitValue::Limited(FREE_LLM_TOKENS_PER_MONTH),
            spend_micros_per_day: LimitValue::Limited(FREE_LLM_SPEND_MICROS_PER_DAY),
            spend_micros_per_month: LimitValue::Limited(FREE_LLM_SPEND_MICROS_PER_MONTH),
        }
    }

    /// Resolve a plan id through the catalog, failing closed to Free for an
    /// unknown/missing plan id.
    pub fn for_plan(plan_id: Option<&str>) -> (String, Self) {
        let key = crate::quotas::normalize_plan_id(plan_id);
        let config = default_product_config();
        let allowance = config
            .plans
            .get(&key)
            .or_else(|| config.plans.get("free"))
            .map(|plan| Self::from_plan_limits(&plan.limits))
            .unwrap_or_else(Self::free);
        (key, allowance)
    }
}

/// Whether a call consumes the organization's platform-funded allowance.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LlmBillingMode {
    Byok,
    UserSubscription,
    Platform,
}

impl LlmBillingMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Byok => "byok",
            Self::UserSubscription => "user_subscription",
            Self::Platform => "platform",
        }
    }

    pub fn consumes_platform_allowance(self) -> bool {
        matches!(self, Self::Platform)
    }
}

/// BYOK keys and user-linked subscription accounts do not consume the
/// platform allowance. Everything else (operator key or keyless free endpoint)
/// is platform-funded capacity and is capped by the organization plan.
pub fn classify_llm_billing_mode(
    has_byok_key: bool,
    is_user_subscription: bool,
) -> LlmBillingMode {
    if has_byok_key {
        LlmBillingMode::Byok
    } else if is_user_subscription {
        LlmBillingMode::UserSubscription
    } else {
        LlmBillingMode::Platform
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LlmBudgetWindow {
    Day,
    Month,
}

impl LlmBudgetWindow {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Day => "day",
            Self::Month => "month",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum LlmBudgetMetric {
    Tokens,
    SpendMicros,
}

impl LlmBudgetMetric {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Tokens => "tokens",
            Self::SpendMicros => "spend_micros",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum LlmBudgetError {
    Exceeded {
        plan_id: String,
        window: LlmBudgetWindow,
        metric: LlmBudgetMetric,
        used: u64,
        requested: u64,
        limit: u64,
    },
    Unavailable(String),
    NotFound,
    Conflict,
}

impl std::fmt::Display for LlmBudgetError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Exceeded {
                plan_id,
                window,
                metric,
                used,
                requested,
                limit,
            } => write!(
                f,
                "LLM {} budget exceeded for the {} plan ({} window): {used} + {requested} requested exceeds limit {limit}; upgrade your plan or configure your own API key in Settings",
                metric.as_str(),
                plan_id,
                window.as_str(),
            ),
            Self::Unavailable(detail) => write!(f, "LLM budget unavailable: {detail}"),
            Self::NotFound => write!(f, "LLM budget reservation was not found"),
            Self::Conflict => write!(f, "LLM budget reservation state conflict"),
        }
    }
}

impl std::error::Error for LlmBudgetError {}

impl From<diesel::result::Error> for LlmBudgetError {
    fn from(error: diesel::result::Error) -> Self {
        Self::Unavailable(error.to_string())
    }
}

/// Current counters for one organization window. Committed usage and
/// in-flight reservations are tracked separately so a release never rewinds
/// committed spend.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct LlmBudgetSnapshot {
    pub tokens_used_day: u64,
    pub tokens_reserved_day: u64,
    pub tokens_used_month: u64,
    pub tokens_reserved_month: u64,
    pub spend_micros_used_day: u64,
    pub spend_micros_reserved_day: u64,
    pub spend_micros_used_month: u64,
    pub spend_micros_reserved_month: u64,
}

fn check_window(
    plan_id: &str,
    window: LlmBudgetWindow,
    metric: LlmBudgetMetric,
    limit: LimitValue,
    used: u64,
    reserved: u64,
    requested: u64,
) -> Result<(), LlmBudgetError> {
    let LimitValue::Limited(limit) = limit else {
        return Ok(());
    };
    let occupied = used.saturating_add(reserved);
    if occupied.saturating_add(requested) > limit {
        return Err(LlmBudgetError::Exceeded {
            plan_id: plan_id.to_string(),
            window,
            metric,
            used: occupied,
            requested,
            limit,
        });
    }
    Ok(())
}

/// Decide one reservation against both daily and monthly limits. Exactly
/// reaching the cap is allowed; one unit over is refused.
pub fn evaluate_llm_reservation(
    snapshot: &LlmBudgetSnapshot,
    allowance: &LlmAllowance,
    plan_id: &str,
    requested_tokens: u64,
    requested_micros: u64,
) -> Result<(), LlmBudgetError> {
    check_window(
        plan_id,
        LlmBudgetWindow::Day,
        LlmBudgetMetric::Tokens,
        allowance.tokens_per_day,
        snapshot.tokens_used_day,
        snapshot.tokens_reserved_day,
        requested_tokens,
    )?;
    check_window(
        plan_id,
        LlmBudgetWindow::Month,
        LlmBudgetMetric::Tokens,
        allowance.tokens_per_month,
        snapshot.tokens_used_month,
        snapshot.tokens_reserved_month,
        requested_tokens,
    )?;
    check_window(
        plan_id,
        LlmBudgetWindow::Day,
        LlmBudgetMetric::SpendMicros,
        allowance.spend_micros_per_day,
        snapshot.spend_micros_used_day,
        snapshot.spend_micros_reserved_day,
        requested_micros,
    )?;
    check_window(
        plan_id,
        LlmBudgetWindow::Month,
        LlmBudgetMetric::SpendMicros,
        allowance.spend_micros_per_month,
        snapshot.spend_micros_used_month,
        snapshot.spend_micros_reserved_month,
        requested_micros,
    )?;
    Ok(())
}

impl LlmBudgetSnapshot {
    /// In-memory equivalent of the SQL reservation transaction. Used by
    /// concurrency tests and policy checks; all counters are current-window.
    pub fn reserve(
        &mut self,
        allowance: &LlmAllowance,
        plan_id: &str,
        requested_tokens: u64,
        requested_micros: u64,
    ) -> Result<(), LlmBudgetError> {
        evaluate_llm_reservation(self, allowance, plan_id, requested_tokens, requested_micros)?;
        self.tokens_reserved_day = self.tokens_reserved_day.saturating_add(requested_tokens);
        self.tokens_reserved_month = self.tokens_reserved_month.saturating_add(requested_tokens);
        self.spend_micros_reserved_day = self
            .spend_micros_reserved_day
            .saturating_add(requested_micros);
        self.spend_micros_reserved_month = self
            .spend_micros_reserved_month
            .saturating_add(requested_micros);
        Ok(())
    }

    pub fn settle(
        &mut self,
        reserved_tokens: u64,
        reserved_micros: u64,
        actual_tokens: u64,
        actual_micros: u64,
    ) {
        self.tokens_reserved_day = self.tokens_reserved_day.saturating_sub(reserved_tokens);
        self.tokens_reserved_month = self.tokens_reserved_month.saturating_sub(reserved_tokens);
        self.spend_micros_reserved_day = self
            .spend_micros_reserved_day
            .saturating_sub(reserved_micros);
        self.spend_micros_reserved_month = self
            .spend_micros_reserved_month
            .saturating_sub(reserved_micros);
        self.tokens_used_day = self.tokens_used_day.saturating_add(actual_tokens);
        self.tokens_used_month = self.tokens_used_month.saturating_add(actual_tokens);
        self.spend_micros_used_day = self.spend_micros_used_day.saturating_add(actual_micros);
        self.spend_micros_used_month = self.spend_micros_used_month.saturating_add(actual_micros);
    }

    pub fn release(&mut self, reserved_tokens: u64, reserved_micros: u64) {
        self.tokens_reserved_day = self.tokens_reserved_day.saturating_sub(reserved_tokens);
        self.tokens_reserved_month = self.tokens_reserved_month.saturating_sub(reserved_tokens);
        self.spend_micros_reserved_day = self
            .spend_micros_reserved_day
            .saturating_sub(reserved_micros);
        self.spend_micros_reserved_month = self
            .spend_micros_reserved_month
            .saturating_sub(reserved_micros);
    }
}

/// Severity for an alert row when committed usage reaches a threshold.
pub fn llm_alert_severity(used: u64, limit: u64) -> Option<&'static str> {
    if limit == 0 {
        return None;
    }
    let percent = (used as u128 * 100) / limit as u128;
    if percent >= 100 {
        Some("exceeded")
    } else if percent >= ALERT_CRITICAL_PERCENT as u128 {
        Some("critical")
    } else if percent >= ALERT_WARNING_PERCENT as u128 {
        Some("warning")
    } else {
        None
    }
}
