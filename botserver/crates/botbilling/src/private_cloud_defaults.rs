//! Default Private Cloud offer catalog (#4236).

use crate::private_cloud::{
    DeploymentMode, OfferComparison, OfferMode, OfferPrice, PrivateCloudCatalog, PrivateCloudOffer,
    PurchaseMode, PRIVATE_CLOUD_PLAN_ID,
};

/// Default catalog for the local seller. Quote requests are enabled for both
/// provider-managed and customer-managed modes; no starting price is published
/// because no complete purchasable minimum configuration is published yet.
#[must_use]
pub fn default_private_cloud_catalog() -> PrivateCloudCatalog {
    let regions = vec!["us".to_string(), "eu".to_string(), "br".to_string()];
    let skus = vec![
        "vps-small".to_string(),
        "vps-medium".to_string(),
        "vps-large".to_string(),
        "vps-xl".to_string(),
        "gpu-basic".to_string(),
        "gpu-pro".to_string(),
        "gpu-enterprise".to_string(),
    ];
    let options = vec!["byok".to_string(), "custom_branding".to_string()];

    let managed = PrivateCloudOffer {
        id: "private-cloud-provider-managed".to_string(),
        plan: PRIVATE_CLOUD_PLAN_ID.to_string(),
        seller: "General Bots".to_string(),
        provider: "General Bots".to_string(),
        display_name: "Private Cloud — provider-managed".to_string(),
        summary: "Dedicated Private Cloud infrastructure operated by General Bots.".to_string(),
        enabled_modes: vec![OfferMode::new(
            PurchaseMode::RequestQuote,
            DeploymentMode::ProviderManaged,
        )],
        allowed_regions: regions.clone(),
        supported_skus: skus.clone(),
        supported_options: options.clone(),
        price: OfferPrice::RequestPricing,
        minimum_configuration: None,
        comparison: OfferComparison {
            operator_upgrades_backups: "General Bots operates upgrades, backups and monitoring".to_string(),
            support: "Provider support plan confirmed in the Billing quote".to_string(),
            region_residency: "Region and residency selected in the quote request".to_string(),
            capacity: "Sized per requested capacity and confirmed in the quote".to_string(),
            data_separation: "Dedicated infrastructure for this organization".to_string(),
            retention: "Retention agreed in the quote".to_string(),
            network_requirements: "Provider-managed public ingress; private networking on request".to_string(),
            availability: "No availability commitment is published before a signed quote".to_string(),
            included_ai_usage: "AI usage and model terms are stated in the quote".to_string(),
            setup_charges: "Confirmed in the quote".to_string(),
            recurring_charges: "Confirmed in the quote".to_string(),
        },
    };

    let customer = PrivateCloudOffer {
        id: "private-cloud-customer-managed".to_string(),
        plan: PRIVATE_CLOUD_PLAN_ID.to_string(),
        seller: "General Bots".to_string(),
        provider: "Customer infrastructure".to_string(),
        display_name: "Private Cloud — customer-managed".to_string(),
        summary: "Supported General Bots installation on infrastructure the customer operates.".to_string(),
        enabled_modes: vec![OfferMode::new(
            PurchaseMode::RequestQuote,
            DeploymentMode::CustomerManaged,
        )],
        allowed_regions: regions,
        supported_skus: skus,
        supported_options: options,
        price: OfferPrice::RequestPricing,
        minimum_configuration: None,
        comparison: OfferComparison {
            operator_upgrades_backups: "Customer operates upgrades and backups with provider guidance".to_string(),
            support: "Support plan confirmed in the Billing quote".to_string(),
            region_residency: "Customer-selected region and residency validated before activation".to_string(),
            capacity: "Customer-provided capacity validated against prerequisites".to_string(),
            data_separation: "Data stays on customer-controlled infrastructure".to_string(),
            retention: "Customer retention policy validated at cutover".to_string(),
            network_requirements: "Customer network, ingress and egress prerequisites must be verified".to_string(),
            availability: "Availability depends on customer infrastructure; no SLA is promised".to_string(),
            included_ai_usage: "AI usage and model terms are stated in the quote".to_string(),
            setup_charges: "Confirmed in the quote".to_string(),
            recurring_charges: "Confirmed in the quote".to_string(),
        },
    };

    PrivateCloudCatalog {
        offers: vec![managed, customer],
    }
}
