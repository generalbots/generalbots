//! Settlement profiles per seller/provider.
//!
//! A paid sale is refused unless the provider has a verified merchant-of-record
//! settlement account for the currency. Credentials never live here — the
//! profile only carries the public account reference and environment.

use botbilling::commerce::{currency_exponent, normalize_currency};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum MerchantOfRecord {
    /// The provider sells and issues the invoice under its own identity.
    Provider,
    /// The platform collects and remits on behalf of the provider. Requires
    /// an explicit supported agreement, allocation and reconciliation model.
    PlatformOnBehalf,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum SettlementEnvironment {
    Test,
    Production,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettlementAllocation {
    pub provider_share_bps: u32,
    pub platform_share_bps: u32,
    pub reconciliation_account: String,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct SettlementProfile {
    pub provider_branch_id: Uuid,
    pub model: MerchantOfRecord,
    pub account_reference: String,
    pub environment: SettlementEnvironment,
    pub allowed_currencies: Vec<String>,
    pub tax_identity: String,
    pub invoice_sequence: String,
    pub commercial_setup_verified: bool,
    pub on_behalf_agreement_ref: Option<String>,
    pub allocation: Option<SettlementAllocation>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettlementRefusal {
    MissingSettlementProfile,
    AccountReferenceMissing,
    TaxIdentityMissing,
    InvoiceSequenceMissing,
    CommercialSetupNotVerified,
    UnsupportedCurrency(String),
    CurrencyNotAllowed(String),
    OnBehalfAgreementMissing,
    AllocationMissing,
    AllocationDoesNotBalance,
    ReconciliationAccountMissing,
    ZeroValueNotPaidSale,
}

impl SettlementRefusal {
    pub fn code(&self) -> &'static str {
        match self {
            Self::MissingSettlementProfile => "settlement_profile_missing",
            Self::AccountReferenceMissing => "settlement_account_missing",
            Self::TaxIdentityMissing => "settlement_tax_identity_missing",
            Self::InvoiceSequenceMissing => "settlement_invoice_sequence_missing",
            Self::CommercialSetupNotVerified => "settlement_setup_unverified",
            Self::UnsupportedCurrency(_) => "settlement_currency_unsupported",
            Self::CurrencyNotAllowed(_) => "settlement_currency_not_allowed",
            Self::OnBehalfAgreementMissing => "settlement_on_behalf_agreement_missing",
            Self::AllocationMissing => "settlement_allocation_missing",
            Self::AllocationDoesNotBalance => "settlement_allocation_invalid",
            Self::ReconciliationAccountMissing => "settlement_reconciliation_missing",
            Self::ZeroValueNotPaidSale => "settlement_zero_value_not_paid",
        }
    }
}

/// Validate that a paid sale may proceed through this settlement profile.
pub fn validate_paid_sale(
    profile: Option<&SettlementProfile>,
    provider_branch_id: Uuid,
    currency: &str,
    due_now_minor: i64,
) -> Result<(), SettlementRefusal> {
    let Some(profile) = profile else {
        return Err(SettlementRefusal::MissingSettlementProfile);
    };
    if due_now_minor <= 0 {
        // Zero-value transitions are free activation/trial, not paid sales;
        // callers must not route them through payment.
        return Err(SettlementRefusal::ZeroValueNotPaidSale);
    }
    if profile.provider_branch_id != provider_branch_id || provider_branch_id.is_nil() {
        return Err(SettlementRefusal::MissingSettlementProfile);
    }
    let currency = normalize_currency(currency);
    currency_exponent(&currency)
        .ok_or_else(|| SettlementRefusal::UnsupportedCurrency(currency.clone()))?;
    if profile.account_reference.trim().is_empty() {
        return Err(SettlementRefusal::AccountReferenceMissing);
    }
    if profile.tax_identity.trim().is_empty() {
        return Err(SettlementRefusal::TaxIdentityMissing);
    }
    if profile.invoice_sequence.trim().is_empty() {
        return Err(SettlementRefusal::InvoiceSequenceMissing);
    }
    if !profile.commercial_setup_verified {
        return Err(SettlementRefusal::CommercialSetupNotVerified);
    }
    if !profile
        .allowed_currencies
        .iter()
        .any(|allowed| normalize_currency(allowed) == currency)
    {
        return Err(SettlementRefusal::CurrencyNotAllowed(currency));
    }
    match profile.model {
        MerchantOfRecord::Provider => Ok(()),
        MerchantOfRecord::PlatformOnBehalf => {
            let agreement = profile
                .on_behalf_agreement_ref
                .as_deref()
                .map(str::trim)
                .unwrap_or("");
            if agreement.is_empty() {
                return Err(SettlementRefusal::OnBehalfAgreementMissing);
            }
            let Some(allocation) = &profile.allocation else {
                return Err(SettlementRefusal::AllocationMissing);
            };
            if allocation.reconciliation_account.trim().is_empty() {
                return Err(SettlementRefusal::ReconciliationAccountMissing);
            }
            if allocation.provider_share_bps.checked_add(allocation.platform_share_bps)
                != Some(10_000)
            {
                return Err(SettlementRefusal::AllocationDoesNotBalance);
            }
            Ok(())
        }
    }
}

pub fn find_settlement_profile<'a>(
    profiles: &'a [SettlementProfile],
    provider_branch_id: Uuid,
) -> Option<&'a SettlementProfile> {
    profiles
        .iter()
        .find(|profile| profile.provider_branch_id == provider_branch_id)
}

/// Processor customer mappings are scoped by seller account and environment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessorCustomerMapping {
    pub provider_branch_id: Uuid,
    pub account_reference: String,
    pub environment: SettlementEnvironment,
    pub customer_branch_id: Uuid,
    pub processor_customer_id: String,
}

pub fn customer_mapping_matches(
    mapping: Option<&ProcessorCustomerMapping>,
    provider_branch_id: Uuid,
    account_reference: &str,
    environment: SettlementEnvironment,
    customer_branch_id: Uuid,
    processor_customer_id: &str,
) -> bool {
    matches!(
        mapping,
        Some(mapping)
            if !provider_branch_id.is_nil()
                && !account_reference.trim().is_empty()
                && !processor_customer_id.trim().is_empty()
                && mapping.provider_branch_id == provider_branch_id
                && mapping.account_reference == account_reference
                && mapping.environment == environment
                && mapping.customer_branch_id == customer_branch_id
                && mapping.processor_customer_id == processor_customer_id
    )
}

/// A processor price mapping belongs to one seller account, environment,
/// offer revision, currency and interval.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ProcessorPriceMapping {
    pub provider_branch_id: Uuid,
    pub account_reference: String,
    pub environment: SettlementEnvironment,
    pub offer_id: Uuid,
    pub offer_revision: u64,
    pub currency: String,
    pub interval: String,
    pub processor_price_id: String,
}

pub fn price_mapping_matches(
    mapping: &ProcessorPriceMapping,
    provider_branch_id: Uuid,
    account_reference: &str,
    environment: SettlementEnvironment,
    offer_id: Uuid,
    offer_revision: u64,
    currency: &str,
    interval: &str,
) -> bool {
    !provider_branch_id.is_nil()
        && !account_reference.trim().is_empty()
        && !mapping.processor_price_id.trim().is_empty()
        && mapping.provider_branch_id == provider_branch_id
        && mapping.account_reference == account_reference
        && mapping.environment == environment
        && mapping.offer_id == offer_id
        && mapping.offer_revision == offer_revision
        && normalize_currency(&mapping.currency) == normalize_currency(currency)
        && mapping.interval.eq_ignore_ascii_case(interval.trim())
}

#[derive(Debug, Default, Clone)]
pub struct SettlementRegistry {
    profiles: Vec<SettlementProfile>,
    processor_prices: Vec<ProcessorPriceMapping>,
    customer_mappings: Vec<ProcessorCustomerMapping>,
}

impl SettlementRegistry {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn register_profile(&mut self, profile: SettlementProfile) {
        self.profiles
            .retain(|existing| existing.provider_branch_id != profile.provider_branch_id);
        self.profiles.push(profile);
    }

    pub fn register_processor_price(&mut self, mapping: ProcessorPriceMapping) {
        self.processor_prices.retain(|existing| {
            existing.provider_branch_id != mapping.provider_branch_id
                || existing.account_reference != mapping.account_reference
                || existing.environment != mapping.environment
                || existing.offer_id != mapping.offer_id
                || existing.offer_revision != mapping.offer_revision
                || normalize_currency(&existing.currency) != normalize_currency(&mapping.currency)
                || !existing.interval.eq_ignore_ascii_case(mapping.interval.trim())
        });
        self.processor_prices.push(mapping);
    }

    pub fn register_customer_mapping(&mut self, mapping: ProcessorCustomerMapping) {
        self.customer_mappings.retain(|existing| {
            existing.provider_branch_id != mapping.provider_branch_id
                || existing.account_reference != mapping.account_reference
                || existing.environment != mapping.environment
                || existing.customer_branch_id != mapping.customer_branch_id
        });
        self.customer_mappings.push(mapping);
    }

    pub fn profile_for(&self, provider_branch_id: Uuid) -> Option<&SettlementProfile> {
        find_settlement_profile(&self.profiles, provider_branch_id)
    }

    pub fn processor_price_for(
        &self,
        provider_branch_id: Uuid,
        account_reference: &str,
        environment: SettlementEnvironment,
        offer_id: Uuid,
        offer_revision: u64,
        currency: &str,
        interval: &str,
    ) -> Option<&ProcessorPriceMapping> {
        self.processor_prices.iter().find(|mapping| {
            price_mapping_matches(
                mapping,
                provider_branch_id,
                account_reference,
                environment,
                offer_id,
                offer_revision,
                currency,
                interval,
            )
        })
    }

    pub fn customer_mapping_for(
        &self,
        provider_branch_id: Uuid,
        account_reference: &str,
        environment: SettlementEnvironment,
        customer_branch_id: Uuid,
        processor_customer_id: &str,
    ) -> Option<&ProcessorCustomerMapping> {
        self.customer_mappings.iter().find(|mapping| {
            customer_mapping_matches(
                Some(mapping),
                provider_branch_id,
                account_reference,
                environment,
                customer_branch_id,
                processor_customer_id,
            )
        })
    }
}

pub fn global_settlement_registry() -> &'static std::sync::Mutex<SettlementRegistry> {
    static REGISTRY: std::sync::OnceLock<std::sync::Mutex<SettlementRegistry>> =
        std::sync::OnceLock::new();
    REGISTRY.get_or_init(|| std::sync::Mutex::new(SettlementRegistry::new()))
}

#[cfg(test)]
#[path = "settlement_tests.rs"]
mod settlement_tests;
