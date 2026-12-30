use crate::ai_subscription::errors::AiSubscriptionError;
use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiBillableUnit {
    TokenInput,
    TokenOutput,
    TokenTotal,
    Request,
    CreditUnit,
}

impl AiBillableUnit {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::TokenInput => "token_input",
            Self::TokenOutput => "token_output",
            Self::TokenTotal => "token_total",
            Self::Request => "request",
            Self::CreditUnit => "credit_unit",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, AiSubscriptionError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "token_input" | "input_tokens" => Ok(Self::TokenInput),
            "token_output" | "output_tokens" => Ok(Self::TokenOutput),
            "token_total" | "tokens" => Ok(Self::TokenTotal),
            "request" | "requests" => Ok(Self::Request),
            "credit_unit" | "unit" | "units" => Ok(Self::CreditUnit),
            _ => Err(AiSubscriptionError::Validation("billable_unit is not supported")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiResetPeriod {
    Daily,
    Weekly,
    Monthly,
    Yearly,
    None,
}

impl AiResetPeriod {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Daily => "daily",
            Self::Weekly => "weekly",
            Self::Monthly => "monthly",
            Self::Yearly => "yearly",
            Self::None => "none",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, AiSubscriptionError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "daily" | "day" => Ok(Self::Daily),
            "weekly" | "week" => Ok(Self::Weekly),
            "monthly" | "month" => Ok(Self::Monthly),
            "yearly" | "annual" | "year" => Ok(Self::Yearly),
            "none" | "never" => Ok(Self::None),
            _ => Err(AiSubscriptionError::Validation("reset_period is not supported")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiExpiryPolicy {
    Never,
    FixedDaysFromPurchase,
    EndOfBillingPeriod,
}

impl AiExpiryPolicy {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Never => "never",
            Self::FixedDaysFromPurchase => "fixed_days_from_purchase",
            Self::EndOfBillingPeriod => "end_of_billing_period",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, AiSubscriptionError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "never" | "none" => Ok(Self::Never),
            "fixed_days_from_purchase" | "fixed_days" | "days" => {
                Ok(Self::FixedDaysFromPurchase)
            }
            "end_of_billing_period" | "billing_period" => Ok(Self::EndOfBillingPeriod),
            _ => Err(AiSubscriptionError::Validation("expiry_policy is not supported")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiAllowanceMode {
    Limited,
    Unlimited,
    Unknown,
}

impl AiAllowanceMode {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Limited => "limited",
            Self::Unlimited => "unlimited",
            Self::Unknown => "unknown",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, AiSubscriptionError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "limited" => Ok(Self::Limited),
            "unlimited" => Ok(Self::Unlimited),
            "unknown" => Ok(Self::Unknown),
            _ => Err(AiSubscriptionError::Validation("allowance_mode is not supported")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum KeyOwnership {
    Byok,
    ProviderPaid,
    PlatformFee,
}

impl KeyOwnership {
    pub fn as_source_type(self) -> BillableSourceType {
        match self {
            Self::Byok => BillableSourceType::Byok,
            Self::ProviderPaid => BillableSourceType::ProviderPaid,
            Self::PlatformFee => BillableSourceType::PlatformFee,
        }
    }

    pub fn consumes_hosted_credits(self) -> bool {
        matches!(self, Self::ProviderPaid)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BillableSourceType {
    Byok,
    ProviderPaid,
    PlatformFee,
}

impl BillableSourceType {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Byok => "byok",
            Self::ProviderPaid => "provider_paid",
            Self::PlatformFee => "platform_fee",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, AiSubscriptionError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "byok" => Ok(Self::Byok),
            "provider_paid" | "provider" => Ok(Self::ProviderPaid),
            "platform_fee" => Ok(Self::PlatformFee),
            _ => Err(AiSubscriptionError::Validation("billable source type is not supported")),
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiOfferStatus {
    Draft,
    Published,
    Retired,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiSubscriptionStatus {
    Active,
    PastDue,
    Canceled,
}

impl AiSubscriptionStatus {
    pub fn parse(raw: &str) -> Result<Self, AiSubscriptionError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "active" => Ok(Self::Active),
            "past_due" => Ok(Self::PastDue),
            "canceled" | "cancelled" => Ok(Self::Canceled),
            _ => Err(AiSubscriptionError::Validation("subscription status is not supported")),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::PastDue => "past_due",
            Self::Canceled => "canceled",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiLedgerState {
    Reserved,
    Settled,
    Released,
    Cancelled,
    PendingReview,
}

impl AiLedgerState {
    pub fn parse(raw: &str) -> Result<Self, AiSubscriptionError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "reserved" => Ok(Self::Reserved),
            "settled" => Ok(Self::Settled),
            "released" => Ok(Self::Released),
            "cancelled" | "canceled" => Ok(Self::Cancelled),
            "pending_review" => Ok(Self::PendingReview),
            _ => Err(AiSubscriptionError::Validation("ledger state is not supported")),
        }
    }

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Reserved => "reserved",
            Self::Settled => "settled",
            Self::Released => "released",
            Self::Cancelled => "cancelled",
            Self::PendingReview => "pending_review",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum AiAdjustmentKind {
    Refund,
    Expiry,
    Correction,
}

impl AiAdjustmentKind {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Refund => "refund",
            Self::Expiry => "expiry",
            Self::Correction => "correction",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, AiSubscriptionError> {
        match raw.trim().to_ascii_lowercase().as_str() {
            "refund" => Ok(Self::Refund),
            "expiry" | "expire" => Ok(Self::Expiry),
            "correction" | "adjustment" => Ok(Self::Correction),
            _ => Err(AiSubscriptionError::Validation("adjustment kind is not supported")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfferDefinition {
    pub provider_org_id: Uuid,
    pub provider_branch_id: Uuid,
    pub product_id: Option<Uuid>,
    pub sku: String,
    pub name: String,
    pub description: Option<String>,
    pub billable_unit: AiBillableUnit,
    pub model_class: String,
    pub measure_input: bool,
    pub measure_output: bool,
    pub allowance_mode: AiAllowanceMode,
    pub included_units: Option<i64>,
    pub reset_period: AiResetPeriod,
    pub reset_timezone: String,
    pub prepaid_pack_units: Option<i64>,
    pub prepaid_pack_sku: Option<String>,
    pub prepaid_pack_price_micros: Option<i64>,
    pub prepaid_expiry_days: Option<i32>,
    pub prepaid_expiry_policy: AiExpiryPolicy,
    pub hard_cap_units: Option<i64>,
    pub overage_opt_in_allowed: bool,
    pub overage_rate_micros_per_unit: Option<i64>,
    pub wholesale_cost_micros_per_unit: i64,
    pub retail_price_micros_per_unit: i64,
    pub platform_fee_micros_per_unit: i64,
    pub currency: String,
    pub entitlement: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiOfferRevision {
    pub id: Uuid,
    pub offer_id: Uuid,
    pub provider_org_id: Uuid,
    pub provider_branch_id: Uuid,
    pub product_id: Option<Uuid>,
    pub sku: String,
    pub name: String,
    pub description: Option<String>,
    pub revision: i32,
    pub billable_unit: AiBillableUnit,
    pub model_class: String,
    pub measure_input: bool,
    pub measure_output: bool,
    pub allowance_mode: AiAllowanceMode,
    pub included_units: Option<i64>,
    pub reset_period: AiResetPeriod,
    pub reset_timezone: String,
    pub prepaid_pack_units: Option<i64>,
    pub prepaid_pack_sku: Option<String>,
    pub prepaid_pack_price_micros: Option<i64>,
    pub prepaid_expiry_days: Option<i32>,
    pub prepaid_expiry_policy: AiExpiryPolicy,
    pub hard_cap_units: Option<i64>,
    pub overage_opt_in_allowed: bool,
    pub overage_rate_micros_per_unit: Option<i64>,
    pub wholesale_cost_micros_per_unit: i64,
    pub retail_price_micros_per_unit: i64,
    pub platform_fee_micros_per_unit: i64,
    pub currency: String,
    pub entitlement: String,
    pub approved_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PublicAiOffer {
    pub offer_id: Uuid,
    pub offer_revision_id: Uuid,
    pub provider_org_id: Uuid,
    pub sku: String,
    pub name: String,
    pub description: Option<String>,
    pub billable_unit: AiBillableUnit,
    pub model_class: String,
    pub measure_input: bool,
    pub measure_output: bool,
    pub allowance_mode: AiAllowanceMode,
    pub included_units: Option<i64>,
    pub reset_period: AiResetPeriod,
    pub reset_timezone: String,
    pub prepaid_pack_units: Option<i64>,
    pub prepaid_pack_sku: Option<String>,
    pub prepaid_pack_price_micros: Option<i64>,
    pub prepaid_expiry_policy: AiExpiryPolicy,
    pub hard_cap_units: Option<i64>,
    pub overage_opt_in_allowed: bool,
    pub overage_rate_micros_per_unit: Option<i64>,
    pub retail_price_micros_per_unit: i64,
    pub platform_fee_micros_per_unit: i64,
    pub currency: String,
    pub entitlement: String,
    pub advertised_unlimited: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateQuoteRequest {
    pub offer_id: Uuid,
    pub quantity: i64,
    pub customer_org_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiQuote {
    pub id: Uuid,
    pub offer_id: Uuid,
    pub offer_revision_id: Uuid,
    pub provider_org_id: Uuid,
    pub customer_org_id: Option<Uuid>,
    pub billable_unit: AiBillableUnit,
    pub model_class: String,
    pub allowance_mode: AiAllowanceMode,
    pub included_units: Option<i64>,
    pub reset_period: AiResetPeriod,
    pub reset_timezone: String,
    pub prepaid_pack_units: Option<i64>,
    pub prepaid_pack_sku: Option<String>,
    pub prepaid_expiry_policy: AiExpiryPolicy,
    pub hard_cap_units: Option<i64>,
    pub overage_opt_in_allowed: bool,
    pub overage_rate_micros_per_unit: Option<i64>,
    /// Internal wholesale basis; never serialized in a customer/public quote.
    #[serde(skip_serializing)]
    pub wholesale_cost_micros_per_unit: i64,
    pub retail_price_micros_per_unit: i64,
    pub platform_fee_micros_per_unit: i64,
    pub currency: String,
    pub entitlement: String,
    pub quantity: i64,
    pub total_micros: i64,
    pub advertised_unlimited: bool,
    pub created_at: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateCreditPackRequest {
    pub offer_id: Uuid,
    pub provider_org_id: Uuid,
    pub sku: String,
    pub name: String,
    pub units: i64,
    pub price_micros: i64,
    pub currency: String,
    pub expiry_days: Option<i32>,
    pub expiry_policy: AiExpiryPolicy,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiCreditPack {
    pub id: Uuid,
    pub offer_id: Uuid,
    pub provider_org_id: Uuid,
    pub sku: String,
    pub name: String,
    pub units: i64,
    pub price_micros: i64,
    pub currency: String,
    pub expiry_days: Option<i32>,
    pub expiry_policy: AiExpiryPolicy,
    pub revision: i32,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreateSubscriptionRequest {
    pub offer_id: Uuid,
    pub customer_org_id: Uuid,
    pub customer_branch_id: Uuid,
    pub bot_id: Uuid,
    pub quote_id: Option<Uuid>,
    pub key_ownership: Option<KeyOwnership>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiSubscription {
    pub id: Uuid,
    pub customer_org_id: Uuid,
    pub customer_branch_id: Uuid,
    pub seller_org_id: Uuid,
    pub offer_id: Uuid,
    pub rate_revision_id: Uuid,
    pub bot_id: Uuid,
    pub status: AiSubscriptionStatus,
    pub allowance_mode: AiAllowanceMode,
    pub included_units: Option<i64>,
    pub hard_cap_units: Option<i64>,
    pub reset_period: AiResetPeriod,
    pub reset_timezone: String,
    pub overage_consent: bool,
    pub period_start: DateTime<Utc>,
    pub period_end: DateTime<Utc>,
    pub revision: AiOfferRevision,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ResolvedBillableSource {
    pub subscription: AiSubscription,
    pub seller_org_id: Uuid,
    pub bot_id: Uuid,
    pub model_id: String,
    pub model_class: String,
    pub provider: String,
    pub key_ownership: KeyOwnership,
    pub billable_source_id: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReserveUsageRequest {
    pub operation_id: String,
    pub metric_component: String,
    pub subscription_id: Uuid,
    pub bot_id: Uuid,
    pub model_id: String,
    pub provider: String,
    pub requested_units: i64,
    pub source_timestamp: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReserveUsageResult {
    pub ledger_id: Uuid,
    pub operation_id: String,
    pub metric_component: String,
    pub state: AiLedgerState,
    pub replayed: bool,
    pub reserved_units: i64,
    pub accepted_units: Option<i64>,
    pub billable_source_type: BillableSourceType,
    pub billable_source_id: String,
    pub charge_micros: i64,
    pub platform_fee_micros: i64,
    pub currency: String,
    pub period_start: DateTime<Utc>,
    pub period_end: DateTime<Utc>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettleUsageRequest {
    pub operation_id: String,
    pub metric_component: String,
    pub accepted_units: Option<i64>,
    pub reviewed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct LedgerEntryView {
    pub id: Uuid,
    pub operation_id: String,
    pub metric_component: String,
    pub customer_org_id: Uuid,
    pub customer_branch_id: Uuid,
    pub seller_org_id: Uuid,
    pub subscription_id: Option<Uuid>,
    pub bot_id: Uuid,
    pub model_id: String,
    pub model_class: String,
    pub billable_source_type: BillableSourceType,
    pub billable_source_id: String,
    pub source_timestamp: DateTime<Utc>,
    pub reserved_units: i64,
    pub accepted_units: Option<i64>,
    pub state: AiLedgerState,
    pub period_start: DateTime<Utc>,
    pub period_end: DateTime<Utc>,
    pub currency: String,
    pub charge_micros: i64,
    pub platform_fee_micros: i64,
    pub replayed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct VerifiedTopupPayment {
    pub processor: String,
    pub environment: String,
    pub settlement_account: String,
    pub payment_id: String,
    pub customer_org_id: Uuid,
    pub provider_org_id: Uuid,
    pub subscription_id: Uuid,
    pub pack_id: Uuid,
    pub amount_micros: i64,
    pub currency: String,
    pub paid_at: DateTime<Utc>,
    pub verified: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiTopupResult {
    pub settlement_id: Uuid,
    pub bucket_id: Uuid,
    pub units: i64,
    pub currency: String,
    pub expires_at: Option<DateTime<Utc>>,
    pub replayed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct CreditAdjustmentRequest {
    pub idempotency_key: String,
    pub kind: AiAdjustmentKind,
    pub settlement_id: Option<Uuid>,
    pub bucket_id: Uuid,
    pub subscription_id: Uuid,
    pub customer_org_id: Uuid,
    pub seller_org_id: Uuid,
    pub units_delta: i64,
    pub currency: Option<String>,
    pub reason: String,
    pub actor_user_id: Option<Uuid>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiCreditAdjustmentResult {
    pub adjustment_id: Uuid,
    pub bucket_id: Uuid,
    pub units_delta: i64,
    pub remaining_units: i64,
    pub replayed: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiAllowanceMeter {
    pub limit_units: i64,
    pub used_units: i64,
    pub remaining_units: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum AiNextUseCharge {
    Included,
    Prepaid,
    Overage { micros: i64, currency: String },
    OverageRequiresConsent { quoted_micros: i64, currency: String },
    Blocked { reason: String },
    Byok { platform_fee_micros: i64, currency: String },
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct AiUsageVisibility {
    pub subscription_id: Uuid,
    pub customer_org_id: Uuid,
    pub seller_org_id: Uuid,
    pub provider_org_id: Uuid,
    pub bot_id: Uuid,
    pub offer_id: Uuid,
    pub rate_revision_id: Uuid,
    pub sku: String,
    pub status: AiSubscriptionStatus,
    pub as_of: DateTime<Utc>,
    pub period_start: DateTime<Utc>,
    pub period_end: DateTime<Utc>,
    pub reset_timezone: String,
    pub allowance_mode: AiAllowanceMode,
    pub included_units: Option<i64>,
    pub allowance_meter: Option<AiAllowanceMeter>,
    pub used_included_units: i64,
    pub remaining_included_units: i64,
    pub prepaid_remaining_units: i64,
    pub total_remaining_units: i64,
    pub unlimited_advertised: bool,
    pub hard_cap_units: Option<i64>,
    pub hard_cap_remaining_units: Option<i64>,
    pub overage_consented: bool,
    pub overage_rate_micros_per_unit: Option<i64>,
    pub currency: String,
    pub key_ownership: KeyOwnership,
    pub next_use_charge: AiNextUseCharge,
    pub platform_fee_micros_per_unit: i64,
    pub topup_review_pending_units: i64,
    pub provider_can_view_prompts: bool,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderUsageRow {
    pub bot_id: Uuid,
    pub model_id: String,
    pub billable_source_type: BillableSourceType,
    pub metric_component: String,
    pub accepted_units: i64,
    pub charge_micros: i64,
    pub platform_fee_micros: i64,
    pub currency: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderUsageCurrencyTotal {
    pub currency: String,
    pub accepted_units: i64,
    pub charge_micros: i64,
    pub platform_fee_micros: i64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProviderUsageSummary {
    pub seller_org_id: Uuid,
    pub as_of: DateTime<Utc>,
    pub period_start: DateTime<Utc>,
    pub period_end: DateTime<Utc>,
    pub rows: Vec<ProviderUsageRow>,
    pub totals_by_currency: Vec<ProviderUsageCurrencyTotal>,
    pub includes_prompt_content: bool,
}
