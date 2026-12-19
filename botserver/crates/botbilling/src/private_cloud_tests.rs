use super::*;

fn fixed_managed_catalog() -> PrivateCloudCatalog {
    let mut offer = default_private_cloud_catalog()
        .offers
        .into_iter()
        .next()
        .expect("default managed offer");
    offer.enabled_modes = vec![
        OfferMode::new(PurchaseMode::RequestQuote, DeploymentMode::ProviderManaged),
        OfferMode::new(PurchaseMode::FixedOrder, DeploymentMode::ProviderManaged),
    ];
    offer.price = OfferPrice::StartingAt {
        amount_cents: 19_900,
        currency: "USD".to_string(),
    };
    offer.minimum_configuration = Some(MinimumConfiguration {
        sku: "vps-medium".to_string(),
        region: "eu".to_string(),
        purchase_mode: PurchaseMode::FixedOrder,
        deployment_mode: DeploymentMode::ProviderManaged,
        monthly_cents: 19_900,
        currency: "USD".to_string(),
    });
    PrivateCloudCatalog { offers: vec![offer] }
}

fn managed_order(offer_id: &str) -> ConfiguredOrderRequest {
    ConfiguredOrderRequest {
        offer_id: offer_id.to_string(),
        purchase_mode: PurchaseMode::FixedOrder,
        deployment_mode: DeploymentMode::ProviderManaged,
        sku: "vps-medium".to_string(),
        region: "eu".to_string(),
        operating_party: "General Bots".to_string(),
        quoted_price_cents: 19_900,
        currency: "USD".to_string(),
        options: vec!["byok".to_string()],
        customer_managed_readiness: None,
    }
}

#[test]
fn default_catalog_never_advertises_a_starting_price_without_a_minimum_configuration() {
    let catalog = default_private_cloud_catalog();
    for offer in &catalog.offers {
        assert_eq!(offer.effective_price(), OfferPrice::RequestPricing);
        assert_eq!(offer.price_display(), "Request pricing");
        assert!(!offer.price_display().contains("9.99"));
    }
}

#[test]
fn quote_requests_are_enabled_per_explicit_mode() {
    let catalog = default_private_cloud_catalog();
    assert!(catalog
        .validate_quote_mode(
            "private-cloud-provider-managed",
            DeploymentMode::ProviderManaged,
            "eu"
        )
        .is_ok());
    assert!(catalog
        .validate_quote_mode(
            "private-cloud-customer-managed",
            DeploymentMode::CustomerManaged,
            "br"
        )
        .is_ok());
    assert!(matches!(
        catalog.validate_quote_mode(
            "private-cloud-provider-managed",
            DeploymentMode::CustomerManaged,
            "eu"
        ),
        Err(OfferValidationError::ModeNotEnabled { .. })
    ));
}

#[test]
fn an_unpurchasable_minimum_configuration_hides_the_starting_price() {
    let base = fixed_managed_catalog()
        .offers
        .into_iter()
        .next()
        .expect("managed offer");

    let mut modes_off = base.clone();
    modes_off.enabled_modes = vec![OfferMode::new(
        PurchaseMode::RequestQuote,
        DeploymentMode::ProviderManaged,
    )];
    assert_eq!(modes_off.effective_price(), OfferPrice::RequestPricing);

    let mut wrong_sku = base.clone();
    if let Some(minimum) = wrong_sku.minimum_configuration.as_mut() {
        minimum.sku = "not-in-catalog".to_string();
    }
    assert_eq!(wrong_sku.effective_price(), OfferPrice::RequestPricing);

    let mut wrong_region = base.clone();
    if let Some(minimum) = wrong_region.minimum_configuration.as_mut() {
        minimum.region = "ap".to_string();
    }
    assert_eq!(wrong_region.effective_price(), OfferPrice::RequestPricing);

    let mut quote_minimum = base.clone();
    if let Some(minimum) = quote_minimum.minimum_configuration.as_mut() {
        minimum.purchase_mode = PurchaseMode::RequestQuote;
    }
    assert_eq!(quote_minimum.effective_price(), OfferPrice::RequestPricing);

    let mut wrong_currency = base;
    if let Some(minimum) = wrong_currency.minimum_configuration.as_mut() {
        minimum.currency = "EUR".to_string();
    }
    assert_eq!(wrong_currency.effective_price(), OfferPrice::RequestPricing);
}

#[test]
fn a_configured_order_must_match_the_published_minimum_configuration() {
    let catalog = fixed_managed_catalog();
    let mut wrong_sku = managed_order("private-cloud-provider-managed");
    wrong_sku.sku = "vps-large".to_string();
    assert!(matches!(
        catalog.validate_configured_order(&wrong_sku, &[]),
        Err(OfferValidationError::SkuDoesNotDescribeDeployment(_))
    ));

    let mut wrong_region = managed_order("private-cloud-provider-managed");
    wrong_region.region = "us".to_string();
    assert!(matches!(
        catalog.validate_configured_order(&wrong_region, &[]),
        Err(OfferValidationError::RegionNotApproved { .. })
    ));

    let mut lower_currency = managed_order("private-cloud-provider-managed");
    lower_currency.currency = "usd".to_string();
    let validated = catalog
        .validate_configured_order(&lower_currency, &[])
        .expect("currency normalizes to the published currency");
    assert_eq!(validated.currency, "USD");
}

#[test]
fn a_starting_price_requires_a_published_purchasable_minimum_configuration() {
    let mut offer = default_private_cloud_catalog()
        .offers
        .into_iter()
        .next()
        .expect("managed offer");
    offer.price = OfferPrice::StartingAt {
        amount_cents: 999,
        currency: "USD".to_string(),
    };
    offer.minimum_configuration = None;
    assert_eq!(offer.effective_price(), OfferPrice::RequestPricing);
    assert_eq!(offer.price_display(), "Request pricing");
}

#[test]
fn a_quote_only_offer_cannot_be_ordered_as_a_fixed_order() {
    let catalog = default_private_cloud_catalog();
    let request = managed_order("private-cloud-provider-managed");
    assert!(matches!(
        catalog.validate_configured_order(&request, &[]),
        Err(OfferValidationError::ModeNotEnabled { .. })
    ));
}

#[test]
fn a_vps_sku_alone_does_not_describe_a_private_deployment() {
    let catalog = fixed_managed_catalog();
    let mut request = managed_order("private-cloud-provider-managed");
    request.sku = PRIVATE_CLOUD_PLAN_ID.to_string();
    assert!(matches!(
        catalog.validate_configured_order(&request, &[]),
        Err(OfferValidationError::SkuDoesNotDescribeDeployment(_))
    ));
}

#[test]
fn a_configured_managed_order_validates_price_region_sku_and_operator() {
    let catalog = fixed_managed_catalog();
    let request = managed_order("private-cloud-provider-managed");
    let validated = catalog
        .validate_configured_order(&request, &[])
        .expect("valid order");
    assert_eq!(validated.seller, "General Bots");
    assert_eq!(validated.provider, "General Bots");
    assert_eq!(validated.terms.ownership, DeploymentOwnership::ProviderDedicated);
    assert_eq!(validated.terms.operator, "General Bots");
    assert_eq!(validated.terms.data_location, "eu");
    assert_eq!(validated.terms.billing_start, BillingStart::OnApproval);
    assert!(validated.requires_payment_gate);
    assert!(validated.provisions_infrastructure);
    assert!(validated.missing_prerequisites.is_empty());
}

#[test]
fn a_price_or_region_or_seller_switch_is_refused() {
    let catalog = fixed_managed_catalog();
    let mut cheap = managed_order("private-cloud-provider-managed");
    cheap.quoted_price_cents = 999;
    assert!(matches!(
        catalog.validate_configured_order(&cheap, &[]),
        Err(OfferValidationError::PriceMismatch { .. })
    ));

    let mut far = managed_order("private-cloud-provider-managed");
    far.region = "ap".to_string();
    assert!(matches!(
        catalog.validate_configured_order(&far, &[]),
        Err(OfferValidationError::RegionNotApproved { .. })
    ));

    let mut rogue = managed_order("private-cloud-provider-managed");
    rogue.operating_party = "Another Seller".to_string();
    assert!(matches!(
        catalog.validate_configured_order(&rogue, &[]),
        Err(OfferValidationError::OperatingPartyNotAuthorized(_))
    ));
}

#[test]
fn customer_managed_order_records_missing_prerequisites_without_provisioning() {
    let mut offer = default_private_cloud_catalog()
        .offers
        .into_iter()
        .nth(1)
        .expect("customer offer");
    offer.enabled_modes.push(OfferMode::new(
        PurchaseMode::FixedOrder,
        DeploymentMode::CustomerManaged,
    ));
    offer.price = OfferPrice::StartingAt {
        amount_cents: 9_900,
        currency: "USD".to_string(),
    };
    offer.minimum_configuration = Some(MinimumConfiguration {
        sku: "vps-small".to_string(),
        region: "eu".to_string(),
        purchase_mode: PurchaseMode::FixedOrder,
        deployment_mode: DeploymentMode::CustomerManaged,
        monthly_cents: 9_900,
        currency: "USD".to_string(),
    });
    let catalog = PrivateCloudCatalog { offers: vec![offer] };
    let mut request = managed_order("private-cloud-customer-managed");
    request.deployment_mode = DeploymentMode::CustomerManaged;
    request.sku = "vps-small".to_string();
    request.quoted_price_cents = 9_900;
    request.operating_party = "customer".to_string();
    request.customer_managed_readiness = Some(CustomerManagedReadiness {
        prerequisites_checked: true,
        missing_prerequisites: vec!["DNS record not delegated".to_string()],
        notes: None,
    });

    let validated = catalog
        .validate_configured_order(&request, &[])
        .expect("order evaluation");
    assert!(!validated.provisions_infrastructure);
    assert_eq!(
        validated.terms.ownership,
        DeploymentOwnership::CustomerInfrastructure
    );
    assert_eq!(validated.terms.billing_start, BillingStart::OnWorkspaceReady);
    assert_eq!(validated.missing_prerequisites, vec!["DNS record not delegated"]);
}

#[test]
fn operating_party_lookup_accepts_customer_identifiers_only_for_customer_managed() {
    let mut offer = default_private_cloud_catalog()
        .offers
        .into_iter()
        .nth(1)
        .expect("customer offer");
    offer.enabled_modes.push(OfferMode::new(
        PurchaseMode::FixedOrder,
        DeploymentMode::CustomerManaged,
    ));
    offer.price = OfferPrice::StartingAt {
        amount_cents: 9_900,
        currency: "USD".to_string(),
    };
    offer.minimum_configuration = Some(MinimumConfiguration {
        sku: "vps-small".to_string(),
        region: "eu".to_string(),
        purchase_mode: PurchaseMode::FixedOrder,
        deployment_mode: DeploymentMode::CustomerManaged,
        monthly_cents: 9_900,
        currency: "USD".to_string(),
    });
    let catalog = PrivateCloudCatalog { offers: vec![offer] };
    let mut request = managed_order("private-cloud-customer-managed");
    request.deployment_mode = DeploymentMode::CustomerManaged;
    request.sku = "vps-small".to_string();
    request.quoted_price_cents = 9_900;
    request.operating_party = "org-123".to_string();
    request.customer_managed_readiness = Some(CustomerManagedReadiness {
        prerequisites_checked: true,
        missing_prerequisites: Vec::new(),
        notes: None,
    });
    assert!(catalog
        .validate_configured_order(&request, &["org-123".to_string()])
        .is_ok());
    assert!(matches!(
        catalog.validate_configured_order(&request, &[]),
        Err(OfferValidationError::OperatingPartyNotAuthorized(_))
    ));
}
