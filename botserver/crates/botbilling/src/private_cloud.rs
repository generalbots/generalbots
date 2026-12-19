//! Explicit Private Cloud offer modes, deployment modes and configured-order
//! validation (#4236).
//!
//! Buying (how to buy) is modelled separately from running (where it runs):
//! a customer can request a quote or place a fixed configurable order, and an
//! installation can be provider-managed dedicated infrastructure or a supported
//! customer-managed installation. Only combinations explicitly enabled on an
//! offer — and inside an approved region — are accepted.

use serde::{Deserialize, Serialize};

pub use crate::private_cloud_defaults::default_private_cloud_catalog;
pub use crate::private_cloud_order::{
    ConfiguredOrderRequest, CustomerManagedReadiness, OfferValidationError, ValidatedOrder,
};

/// Plan id whose product must not imply a complete deployment from a VPS SKU.
pub const PRIVATE_CLOUD_PLAN_ID: &str = "private-cloud";

/// How the customer buys the offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum PurchaseMode {
    /// Trackable inquiry; creates no charge, invoice or server order.
    RequestQuote,
    /// Fixed configurable order with a published price and payment gate.
    FixedOrder,
}

impl PurchaseMode {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::RequestQuote => "request_quote",
            Self::FixedOrder => "fixed_order",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "request_quote" | "request-quote" | "quote" => Some(Self::RequestQuote),
            "fixed_order" | "fixed-order" | "order" => Some(Self::FixedOrder),
            _ => None,
        }
    }

    #[must_use]
    pub fn requires_payment_before_provisioning(self) -> bool {
        matches!(self, Self::FixedOrder)
    }
}

/// Who operates the installation (upgrades, backups and support).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeploymentMode {
    /// Dedicated infrastructure provisioned and operated by the provider.
    ProviderManaged,
    /// Supported installation on infrastructure operated by the customer.
    CustomerManaged,
}

impl DeploymentMode {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ProviderManaged => "provider_managed",
            Self::CustomerManaged => "customer_managed",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "provider_managed" | "provider-managed" | "managed" => Some(Self::ProviderManaged),
            "customer_managed" | "customer-managed" | "customer" | "on_premise" | "self_hosted" => {
                Some(Self::CustomerManaged)
            }
            _ => None,
        }
    }

    #[must_use]
    pub fn provisions_infrastructure(self) -> bool {
        matches!(self, Self::ProviderManaged)
    }
}

/// One buying/running combination enabled on an offer.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct OfferMode {
    pub purchase: PurchaseMode,
    pub deployment: DeploymentMode,
}

impl OfferMode {
    #[must_use]
    pub fn new(purchase: PurchaseMode, deployment: DeploymentMode) -> Self {
        Self {
            purchase,
            deployment,
        }
    }
}

/// Ownership of the installation's infrastructure.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DeploymentOwnership {
    ProviderDedicated,
    CustomerInfrastructure,
}

impl DeploymentOwnership {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::ProviderDedicated => "provider_dedicated",
            Self::CustomerInfrastructure => "customer_infrastructure",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "provider_dedicated" | "provider" => Some(Self::ProviderDedicated),
            "customer_infrastructure" | "customer" => Some(Self::CustomerInfrastructure),
            _ => None,
        }
    }
}

/// When the recurring charge for a deployment starts.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum BillingStart {
    OnApproval,
    OnInfrastructureReady,
    OnWorkspaceReady,
}

impl BillingStart {
    #[must_use]
    pub fn as_str(self) -> &'static str {
        match self {
            Self::OnApproval => "on_approval",
            Self::OnInfrastructureReady => "on_infrastructure_ready",
            Self::OnWorkspaceReady => "on_workspace_ready",
        }
    }

    #[must_use]
    pub fn parse(value: &str) -> Option<Self> {
        match value.trim().to_ascii_lowercase().as_str() {
            "on_approval" | "approval" => Some(Self::OnApproval),
            "on_infrastructure_ready" | "infrastructure_ready" => Some(Self::OnInfrastructureReady),
            "on_workspace_ready" | "workspace_ready" => Some(Self::OnWorkspaceReady),
            _ => None,
        }
    }
}

/// Deployment facts shown before purchase: owner, operator, data location and
/// billing start.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct DeploymentTerms {
    pub ownership: DeploymentOwnership,
    pub operator: String,
    pub data_location: String,
    pub billing_start: BillingStart,
}

/// Display price for an offer. A starting price is only valid when the offer
/// also publishes an actual purchasable minimum configuration.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(tag = "kind", rename_all = "snake_case")]
pub enum OfferPrice {
    StartingAt { amount_cents: u64, currency: String },
    RequestPricing,
}

impl OfferPrice {
    #[must_use]
    pub fn starting_price_cents(&self) -> Option<u64> {
        match self {
            Self::StartingAt { amount_cents, .. } => Some(*amount_cents),
            Self::RequestPricing => None,
        }
    }

    #[must_use]
    pub fn display(&self) -> String {
        match self {
            Self::StartingAt {
                amount_cents,
                currency,
            } => format!("From {:.2} {}", *amount_cents as f64 / 100.0, currency),
            Self::RequestPricing => "Request pricing".to_string(),
        }
    }
}

/// Minimum configuration that makes a starting price an actual purchasable
/// order instead of a VPS SKU pretending to be a private deployment.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct MinimumConfiguration {
    pub sku: String,
    pub region: String,
    pub purchase_mode: PurchaseMode,
    pub deployment_mode: DeploymentMode,
    pub monthly_cents: u64,
    pub currency: String,
}

/// Plain-language comparison fields the offer page and quote form must show.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfferComparison {
    pub operator_upgrades_backups: String,
    pub support: String,
    pub region_residency: String,
    pub capacity: String,
    pub data_separation: String,
    pub retention: String,
    pub network_requirements: String,
    pub availability: String,
    pub included_ai_usage: String,
    pub setup_charges: String,
    pub recurring_charges: String,
}

/// One Private Cloud offer. `seller` is the commercial seller of record and is
/// never changed by a compute fallback.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivateCloudOffer {
    pub id: String,
    pub plan: String,
    pub seller: String,
    pub provider: String,
    pub display_name: String,
    pub summary: String,
    pub enabled_modes: Vec<OfferMode>,
    pub allowed_regions: Vec<String>,
    pub supported_skus: Vec<String>,
    pub supported_options: Vec<String>,
    pub price: OfferPrice,
    pub minimum_configuration: Option<MinimumConfiguration>,
    pub comparison: OfferComparison,
}

impl PrivateCloudOffer {
    #[must_use]
    pub fn supports(&self, mode: OfferMode) -> bool {
        self.enabled_modes.contains(&mode)
    }

    #[must_use]
    pub fn supports_region(&self, region: &str) -> bool {
        let wanted = region.trim();
        !wanted.is_empty()
            && self
                .allowed_regions
                .iter()
                .any(|allowed| allowed.trim().eq_ignore_ascii_case(wanted))
    }

    #[must_use]
    pub fn supports_option(&self, option: &str) -> bool {
        self.supported_options
            .iter()
            .any(|allowed| allowed.eq_ignore_ascii_case(option.trim()))
    }

    fn minimum_configuration_matches(&self, minimum: &MinimumConfiguration) -> bool {
        let sku = minimum.sku.trim();
        minimum.purchase_mode == PurchaseMode::FixedOrder
            && self.supports(OfferMode::new(
                minimum.purchase_mode,
                minimum.deployment_mode,
            ))
            && !sku.is_empty()
            && !sku.eq_ignore_ascii_case(PRIVATE_CLOUD_PLAN_ID)
            && self
                .supported_skus
                .iter()
                .any(|supported| supported.trim().eq_ignore_ascii_case(sku))
            && self.supports_region(&minimum.region)
    }

    /// Returns the published minimum configuration only when it is an actual
    /// purchasable fixed order for this offer and matches the advertised
    /// starting price.
    #[must_use]
    pub fn purchasable_minimum_configuration(&self) -> Option<&MinimumConfiguration> {
        let minimum = self.minimum_configuration.as_ref()?;
        let OfferPrice::StartingAt {
            amount_cents,
            currency,
        } = &self.price
        else {
            return None;
        };
        if !self.minimum_configuration_matches(minimum) || minimum.currency.trim().is_empty() {
            return None;
        }
        if *amount_cents != minimum.monthly_cents
            || !currency
                .trim()
                .eq_ignore_ascii_case(minimum.currency.trim())
        {
            return None;
        }
        Some(minimum)
    }

    /// The price actually allowed on screen: a starting price is shown only
    /// when a complete, purchasable minimum configuration is published for it.
    #[must_use]
    pub fn effective_price(&self) -> OfferPrice {
        match (&self.price, self.purchasable_minimum_configuration()) {
            (
                OfferPrice::StartingAt {
                    amount_cents,
                    currency,
                },
                Some(_),
            ) => OfferPrice::StartingAt {
                amount_cents: *amount_cents,
                currency: currency.clone(),
            },
            _ => OfferPrice::RequestPricing,
        }
    }

    #[must_use]
    pub fn price_display(&self) -> String {
        self.effective_price().display()
    }

    #[must_use]
    pub fn terms_for(&self, mode: OfferMode, region: &str) -> DeploymentTerms {
        match mode.deployment {
            DeploymentMode::ProviderManaged => DeploymentTerms {
                ownership: DeploymentOwnership::ProviderDedicated,
                operator: self.provider.clone(),
                data_location: region.trim().to_string(),
                billing_start: BillingStart::OnApproval,
            },
            DeploymentMode::CustomerManaged => DeploymentTerms {
                ownership: DeploymentOwnership::CustomerInfrastructure,
                operator: "Customer".to_string(),
                data_location: region.trim().to_string(),
                billing_start: BillingStart::OnWorkspaceReady,
            },
        }
    }
}

/// Catalog of offers published by sellers in this installation.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct PrivateCloudCatalog {
    pub offers: Vec<PrivateCloudOffer>,
}

impl PrivateCloudCatalog {
    #[must_use]
    pub fn offer(&self, offer_id: &str) -> Option<&PrivateCloudOffer> {
        self.offers
            .iter()
            .find(|offer| offer.id.eq_ignore_ascii_case(offer_id.trim()))
    }

    /// Validates a quote-path selection. A quote request never validates or
    /// charges a price and never calls a provisioning service.
    pub fn validate_quote_mode(
        &self,
        offer_id: &str,
        deployment: DeploymentMode,
        region: &str,
    ) -> Result<&PrivateCloudOffer, OfferValidationError> {
        let offer = self
            .offer(offer_id)
            .ok_or_else(|| OfferValidationError::UnknownOffer(offer_id.to_string()))?;
        let mode = OfferMode::new(PurchaseMode::RequestQuote, deployment);
        if !offer.supports(mode) {
            return Err(OfferValidationError::ModeNotEnabled {
                offer_id: offer.id.clone(),
                mode,
            });
        }
        if !offer.supports_region(region) {
            return Err(OfferValidationError::RegionNotApproved {
                offer_id: offer.id.clone(),
                region: region.trim().to_string(),
            });
        }
        Ok(offer)
    }

    /// Validates a fixed configurable order before any payment, approval or
    /// provisioning gate is crossed.
    pub fn validate_configured_order(
        &self,
        request: &ConfiguredOrderRequest,
        authorized_customer_parties: &[String],
    ) -> Result<ValidatedOrder, OfferValidationError> {
        crate::private_cloud_order::validate_configured_order(
            self,
            request,
            authorized_customer_parties,
        )
    }
}

#[cfg(test)]
#[path = "private_cloud_tests.rs"]
mod tests;
