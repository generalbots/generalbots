use super::*;

fn provider(seller: Uuid, account: &str, env: SettlementEnvironment) -> SettlementProfile {
    SettlementProfile {
        provider_branch_id: seller,
        model: MerchantOfRecord::Provider,
        account_reference: account.into(),
        environment: env,
        allowed_currencies: vec!["USD".into(), "JPY".into(), "KWD".into()],
        tax_identity: "TAX-1".into(),
        invoice_sequence: "SEL-A-INV".into(),
        commercial_setup_verified: true,
        on_behalf_agreement_ref: None,
        allocation: None,
    }
}

#[test]
fn provider_settlement_accounts_a_and_b_are_isolated_by_provider() {
    let seller_a = Uuid::from_bytes([1; 16]);
    let seller_b = Uuid::from_bytes([2; 16]);
    let profiles = vec![
        provider(seller_a, "acct_a", SettlementEnvironment::Test),
        provider(seller_b, "acct_b", SettlementEnvironment::Test),
    ];
    let a = find_settlement_profile(&profiles, seller_a).expect("A profile");
    let b = find_settlement_profile(&profiles, seller_b).expect("B profile");
    assert_eq!(a.account_reference, "acct_a");
    assert_eq!(b.account_reference, "acct_b");
    assert_eq!(
        validate_paid_sale(Some(a), seller_a, "usd", 399),
        Ok(())
    );
    assert_eq!(
        validate_paid_sale(Some(b), seller_a, "usd", 399),
        Err(SettlementRefusal::MissingSettlementProfile)
    );
}

#[test]
fn missing_or_unverified_profile_blocks_paid_sales() {
    let seller = Uuid::from_bytes([1; 16]);
    assert_eq!(
        validate_paid_sale(None, seller, "usd", 399),
        Err(SettlementRefusal::MissingSettlementProfile)
    );
    let mut profile = provider(seller, "acct_a", SettlementEnvironment::Test);
    profile.commercial_setup_verified = false;
    assert_eq!(
        validate_paid_sale(Some(&profile), seller, "usd", 399),
        Err(SettlementRefusal::CommercialSetupNotVerified)
    );
    profile.commercial_setup_verified = true;
    profile.account_reference = " ".into();
    assert_eq!(
        validate_paid_sale(Some(&profile), seller, "usd", 399),
        Err(SettlementRefusal::AccountReferenceMissing)
    );
    profile.account_reference = "acct_a".into();
    profile.environment = SettlementEnvironment::Production;
    assert_eq!(validate_paid_sale(Some(&profile), seller, "usd", 399), Ok(()));
    assert_eq!(
        validate_paid_sale(Some(&profile), seller, "usd", 0),
        Err(SettlementRefusal::ZeroValueNotPaidSale)
    );
}

#[test]
fn currency_and_on_behalf_requirements_are_enforced() {
    let seller = Uuid::from_bytes([1; 16]);
    let mut profile = provider(seller, "acct_a", SettlementEnvironment::Test);
    assert_eq!(
        validate_paid_sale(Some(&profile), seller, "EUR", 399),
        Err(SettlementRefusal::CurrencyNotAllowed("EUR".into()))
    );
    profile.model = MerchantOfRecord::PlatformOnBehalf;
    assert_eq!(
        validate_paid_sale(Some(&profile), seller, "usd", 399),
        Err(SettlementRefusal::OnBehalfAgreementMissing)
    );
    profile.on_behalf_agreement_ref = Some("agreement-7".into());
    profile.allocation = Some(SettlementAllocation {
        provider_share_bps: 9000,
        platform_share_bps: 500,
        reconciliation_account: "recon".into(),
    });
    assert_eq!(
        validate_paid_sale(Some(&profile), seller, "usd", 399),
        Err(SettlementRefusal::AllocationDoesNotBalance)
    );
    profile.allocation = Some(SettlementAllocation {
        provider_share_bps: 9000,
        platform_share_bps: 1000,
        reconciliation_account: "recon".into(),
    });
    assert_eq!(validate_paid_sale(Some(&profile), seller, "usd", 399), Ok(()));
}

#[test]
fn registry_replaces_scoped_mappings_and_rejects_blank_scope() {
    let seller = Uuid::from_bytes([1; 16]);
    let customer = Uuid::from_bytes([9; 16]);
    let offer = Uuid::from_bytes([4; 16]);
    let mut registry = SettlementRegistry::new();

    let mut price = ProcessorPriceMapping {
        provider_branch_id: seller,
        account_reference: "acct_a".into(),
        environment: SettlementEnvironment::Test,
        offer_id: offer,
        offer_revision: 2,
        currency: "USD".into(),
        interval: "monthly".into(),
        processor_price_id: "price_old".into(),
    };
    registry.register_processor_price(price.clone());
    price.processor_price_id = "price_new".into();
    registry.register_processor_price(price.clone());
    assert_eq!(registry.processor_prices.len(), 1);
    assert_eq!(
        registry
            .processor_price_for(
                seller,
                "acct_a",
                SettlementEnvironment::Test,
                offer,
                2,
                "usd",
                "monthly",
            )
            .map(|mapping| mapping.processor_price_id.as_str()),
        Some("price_new")
    );
    let mut blank_account = price;
    blank_account.account_reference = " ".into();
    assert!(!price_mapping_matches(
        &blank_account,
        seller,
        " ",
        SettlementEnvironment::Test,
        offer,
        2,
        "usd",
        "monthly"
    ));

    let mut customer_mapping = ProcessorCustomerMapping {
        provider_branch_id: seller,
        account_reference: "acct_a".into(),
        environment: SettlementEnvironment::Test,
        customer_branch_id: customer,
        processor_customer_id: "cus_old".into(),
    };
    registry.register_customer_mapping(customer_mapping.clone());
    customer_mapping.processor_customer_id = "cus_new".into();
    registry.register_customer_mapping(customer_mapping);
    assert_eq!(registry.customer_mappings.len(), 1);
    assert_eq!(
        registry
            .customer_mapping_for(
                seller,
                "acct_a",
                SettlementEnvironment::Test,
                customer,
                "cus_new",
            )
            .map(|mapping| mapping.processor_customer_id.as_str()),
        Some("cus_new")
    );
}

#[test]
fn customer_and_price_mappings_are_scoped_by_account_and_environment() {
    let seller = Uuid::from_bytes([1; 16]);
    let customer = Uuid::from_bytes([9; 16]);
    let mapping = ProcessorCustomerMapping {
        provider_branch_id: seller,
        account_reference: "acct_a".into(),
        environment: SettlementEnvironment::Test,
        customer_branch_id: customer,
        processor_customer_id: "cus_a".into(),
    };
    assert!(customer_mapping_matches(
        Some(&mapping),
        seller,
        "acct_a",
        SettlementEnvironment::Test,
        customer,
        "cus_a"
    ));
    assert!(!customer_mapping_matches(
        Some(&mapping),
        seller,
        "acct_a",
        SettlementEnvironment::Production,
        customer,
        "cus_a"
    ));
    let price = ProcessorPriceMapping {
        provider_branch_id: seller,
        account_reference: "acct_a".into(),
        environment: SettlementEnvironment::Test,
        offer_id: Uuid::from_bytes([4; 16]),
        offer_revision: 2,
        currency: "USD".into(),
        interval: "monthly".into(),
        processor_price_id: "price_a_shared_v2".into(),
    };
    assert!(price_mapping_matches(
        &price,
        seller,
        "acct_a",
        SettlementEnvironment::Test,
        Uuid::from_bytes([4; 16]),
        2,
        "usd",
        "monthly"
    ));
    assert!(!price_mapping_matches(
        &price,
        seller,
        "acct_b",
        SettlementEnvironment::Test,
        Uuid::from_bytes([4; 16]),
        2,
        "usd",
        "monthly"
    ));
}
