//! Configured-order validation for Private Cloud offers (#4236).

use serde::{Deserialize, Serialize};
use std::fmt;

use crate::private_cloud::{
    DeploymentMode, DeploymentTerms, OfferMode, OfferPrice, PrivateCloudCatalog,
    PrivateCloudOffer, PurchaseMode, PRIVATE_CLOUD_PLAN_ID,
};

/// Customer-managed readiness declaration collected before ordering. Missing
/// entries keep the deployment in a recoverable `needs_attention` state.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct CustomerManagedReadiness {
    pub prerequisites_checked: bool,
    #[serde(default)]
    pub missing_prerequisites: Vec<String>,
    #[serde(default)]
    pub notes: Option<String>,
}

/// Request to place a configured Private Cloud order.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ConfiguredOrderRequest {
    pub offer_id: String,
    pub purchase_mode: PurchaseMode,
    pub deployment_mode: DeploymentMode,
    pub sku: String,
    pub region: String,
    pub operating_party: String,
    pub quoted_price_cents: u64,
    pub currency: String,
    #[serde(default)]
    pub options: Vec<String>,
    #[serde(default)]
    pub customer_managed_readiness: Option<CustomerManagedReadiness>,
}

/// Validated order returned to the deployment job owner. Infrastructure is
/// still not provisioned here; provider-managed orders wait for the payment and
/// approval gate.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct ValidatedOrder {
    pub offer_id: String,
    pub seller: String,
    pub provider: String,
    pub mode: OfferMode,
    pub sku: String,
    pub region: String,
    pub terms: DeploymentTerms,
    pub quoted_price_cents: u64,
    pub currency: String,
    pub requires_payment_gate: bool,
    pub provisions_infrastructure: bool,
    pub missing_prerequisites: Vec<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum OfferValidationError {
    UnknownOffer(String),
    ModeNotEnabled {
        offer_id: String,
        mode: OfferMode,
    },
    RegionNotApproved {
        offer_id: String,
        region: String,
    },
    NotAConfiguredOrder {
        offer_id: String,
    },
    SkuDoesNotDescribeDeployment(String),
    UnsupportedSku(String),
    UnsupportedOption(String),
    PublishedPriceRequired(String),
    PriceMismatch {
        expected_cents: u64,
        actual_cents: u64,
    },
    CurrencyMismatch(String),
    OperatingPartyNotAuthorized(String),
}

impl fmt::Display for OfferValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnknownOffer(id) => write!(f, "unknown Private Cloud offer `{id}`"),
            Self::ModeNotEnabled { offer_id, mode } => write!(
                f,
                "offer `{offer_id}` does not enable {} / {}",
                mode.purchase.as_str(),
                mode.deployment.as_str()
            ),
            Self::RegionNotApproved { offer_id, region } => {
                write!(f, "region `{region}` is not approved for offer `{offer_id}`")
            }
            Self::NotAConfiguredOrder { offer_id } => {
                write!(f, "offer `{offer_id}` requires a quote request, not a fixed order")
            }
            Self::SkuDoesNotDescribeDeployment(sku) => write!(
                f,
                "`{sku}` is not a complete Private Cloud deployment configuration"
            ),
            Self::UnsupportedSku(sku) => write!(f, "SKU `{sku}` is not offered by this offer"),
            Self::UnsupportedOption(option) => write!(f, "option `{option}` is not offered"),
            Self::PublishedPriceRequired(offer_id) => write!(
                f,
                "offer `{offer_id}` has no published purchasable minimum configuration; request pricing instead"
            ),
            Self::PriceMismatch {
                expected_cents,
                actual_cents,
            } => write!(
                f,
                "quoted price {actual_cents} does not match published price {expected_cents}"
            ),
            Self::CurrencyMismatch(currency) => write!(f, "currency `{currency}` does not match the offer"),
            Self::OperatingPartyNotAuthorized(party) => {
                write!(f, "operating party `{party}` is not authorized for this mode")
            }
        }
    }
}

impl std::error::Error for OfferValidationError {}

pub(crate) fn validate_configured_order(
    catalog: &PrivateCloudCatalog,
    request: &ConfiguredOrderRequest,
    authorized_customer_parties: &[String],
) -> Result<ValidatedOrder, OfferValidationError> {
    let offer = catalog
        .offer(&request.offer_id)
        .ok_or_else(|| OfferValidationError::UnknownOffer(request.offer_id.clone()))?;
    let mode = OfferMode::new(request.purchase_mode, request.deployment_mode);
    if request.purchase_mode != PurchaseMode::FixedOrder {
        return Err(OfferValidationError::NotAConfiguredOrder {
            offer_id: offer.id.clone(),
        });
    }
    if !offer.supports(mode) {
        return Err(OfferValidationError::ModeNotEnabled {
            offer_id: offer.id.clone(),
            mode,
        });
    }
    if !offer.supports_region(&request.region) {
        return Err(OfferValidationError::RegionNotApproved {
            offer_id: offer.id.clone(),
            region: request.region.trim().to_string(),
        });
    }
    let sku = request.sku.trim();
    if sku.is_empty() || sku.eq_ignore_ascii_case(PRIVATE_CLOUD_PLAN_ID) {
        return Err(OfferValidationError::SkuDoesNotDescribeDeployment(
            request.sku.clone(),
        ));
    }
    if !offer
        .supported_skus
        .iter()
        .any(|supported| supported.eq_ignore_ascii_case(sku))
    {
        return Err(OfferValidationError::UnsupportedSku(request.sku.clone()));
    }
    for option in &request.options {
        if !option.trim().is_empty() && !offer.supports_option(option) {
            return Err(OfferValidationError::UnsupportedOption(option.clone()));
        }
    }
    let minimum = offer
        .purchasable_minimum_configuration()
        .ok_or_else(|| OfferValidationError::PublishedPriceRequired(offer.id.clone()))?;
    if minimum.deployment_mode != request.deployment_mode {
        return Err(OfferValidationError::PublishedPriceRequired(offer.id.clone()));
    }
    if !minimum.sku.trim().eq_ignore_ascii_case(sku) {
        return Err(OfferValidationError::SkuDoesNotDescribeDeployment(
            request.sku.clone(),
        ));
    }
    if !minimum.region.trim().eq_ignore_ascii_case(request.region.trim()) {
        return Err(OfferValidationError::RegionNotApproved {
            offer_id: offer.id.clone(),
            region: request.region.trim().to_string(),
        });
    }
    let (expected_cents, expected_currency) = match &offer.price {
        OfferPrice::StartingAt {
            amount_cents,
            currency,
        } => (*amount_cents, currency.trim().to_string()),
        OfferPrice::RequestPricing => {
            return Err(OfferValidationError::PublishedPriceRequired(offer.id.clone()));
        }
    };
    if request.quoted_price_cents != expected_cents {
        return Err(OfferValidationError::PriceMismatch {
            expected_cents,
            actual_cents: request.quoted_price_cents,
        });
    }
    if !request.currency.trim().eq_ignore_ascii_case(&expected_currency) {
        return Err(OfferValidationError::CurrencyMismatch(request.currency.clone()));
    }
    validate_operating_party(offer, request, authorized_customer_parties)?;

    let missing_prerequisites = match mode.deployment {
        DeploymentMode::ProviderManaged => Vec::new(),
        DeploymentMode::CustomerManaged => customer_managed_missing(request),
    };

    Ok(ValidatedOrder {
        offer_id: offer.id.clone(),
        seller: offer.seller.clone(),
        provider: offer.provider.clone(),
        mode,
        sku: minimum.sku.trim().to_string(),
        region: request.region.trim().to_string(),
        terms: offer.terms_for(mode, &request.region),
        quoted_price_cents: expected_cents,
        currency: expected_currency,
        requires_payment_gate: request.purchase_mode.requires_payment_before_provisioning(),
        provisions_infrastructure: request.deployment_mode.provisions_infrastructure(),
        missing_prerequisites,
    })
}

fn validate_operating_party(
    offer: &PrivateCloudOffer,
    request: &ConfiguredOrderRequest,
    authorized_customer_parties: &[String],
) -> Result<(), OfferValidationError> {
    let party = request.operating_party.trim();
    if party.is_empty() {
        return Err(OfferValidationError::OperatingPartyNotAuthorized(
            "operating party is required".to_string(),
        ));
    }
    let allowed = match request.deployment_mode {
        DeploymentMode::ProviderManaged => {
            party.eq_ignore_ascii_case(&offer.provider) || party.eq_ignore_ascii_case(&offer.seller)
        }
        DeploymentMode::CustomerManaged => {
            party.eq_ignore_ascii_case("customer")
                || authorized_customer_parties
                    .iter()
                    .any(|allowed| allowed.trim().eq_ignore_ascii_case(party))
        }
    };
    if allowed {
        Ok(())
    } else {
        Err(OfferValidationError::OperatingPartyNotAuthorized(
            party.to_string(),
        ))
    }
}

fn customer_managed_missing(request: &ConfiguredOrderRequest) -> Vec<String> {
    match &request.customer_managed_readiness {
        None => vec!["customer-managed readiness check not provided".to_string()],
        Some(readiness) if !readiness.prerequisites_checked => {
            if readiness.missing_prerequisites.is_empty() {
                vec!["customer-managed prerequisites not verified".to_string()]
            } else {
                readiness.missing_prerequisites.clone()
            }
        }
        Some(readiness) => readiness.missing_prerequisites.clone(),
    }
}
