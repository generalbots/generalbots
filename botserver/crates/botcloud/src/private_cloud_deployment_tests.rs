use super::*;
use botbilling::private_cloud::{
    default_private_cloud_catalog, ConfiguredOrderRequest, CustomerManagedReadiness,
    DeploymentOwnership, MinimumConfiguration, OfferMode, OfferPrice, OfferValidationError,
    PrivateCloudCatalog, PurchaseMode,
};
use chrono::TimeZone;

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 16, 12, 0, 0)
        .single()
        .expect("timestamp")
}

fn fixed_catalog(deployment_mode: DeploymentMode) -> PrivateCloudCatalog {
    let mut offer = default_private_cloud_catalog()
        .offers
        .into_iter()
        .find(|offer| {
            offer
                .enabled_modes
                .iter()
                .any(|mode| mode.deployment == deployment_mode)
        })
        .expect("offer for mode");
    offer.enabled_modes.push(OfferMode::new(
        PurchaseMode::FixedOrder,
        deployment_mode,
    ));
    offer.price = OfferPrice::StartingAt {
        amount_cents: 9_900,
        currency: "USD".to_string(),
    };
    offer.minimum_configuration = Some(MinimumConfiguration {
        sku: "vps-small".to_string(),
        region: "eu".to_string(),
        purchase_mode: PurchaseMode::FixedOrder,
        deployment_mode,
        monthly_cents: 9_900,
        currency: "USD".to_string(),
    });
    PrivateCloudCatalog { offers: vec![offer] }
}

fn request(mode: DeploymentMode) -> CreateDeploymentRequest {
    CreateDeploymentRequest {
        offer_id: if mode == DeploymentMode::ProviderManaged {
            "private-cloud-provider-managed".to_string()
        } else {
            "private-cloud-customer-managed".to_string()
        },
        purchase_mode: PurchaseMode::FixedOrder,
        deployment_mode: mode,
        sku: "vps-small".to_string(),
        region: "eu".to_string(),
        operating_party: if mode == DeploymentMode::ProviderManaged {
            "General Bots".to_string()
        } else {
            "customer".to_string()
        },
        quoted_price_cents: 9_900,
        currency: Some("USD".to_string()),
        options: Vec::new(),
        customer_managed_readiness: if mode == DeploymentMode::CustomerManaged {
            Some(CustomerManagedReadiness {
                prerequisites_checked: true,
                missing_prerequisites: Vec::new(),
                notes: None,
            })
        } else {
            None
        },
        quote_request_id: None,
        workspace_id: None,
    }
}

fn deployment(mode: DeploymentMode) -> PrivateCloudDeployment {
    let catalog = fixed_catalog(mode);
    let req = request(mode);
    let validated = catalog
        .validate_configured_order(&req.to_order_request(), &["customer".to_string()])
        .expect("validated order");
    build_deployment(
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        &req,
        validated,
        now(),
    )
}

#[test]
fn deployment_records_ownership_operator_location_and_billing_start() {
    let managed = deployment(DeploymentMode::ProviderManaged);
    assert_eq!(managed.status, "requested");
    assert_eq!(managed.ownership, "provider_dedicated");
    assert_eq!(managed.operator, "General Bots");
    assert_eq!(managed.data_location, "eu");
    assert_eq!(managed.billing_start, "on_approval");
    assert_eq!(managed.seller, "General Bots");
    assert!(!managed.infrastructure_ready);
    assert!(!managed.workspace_ready);

    let customer = deployment(DeploymentMode::CustomerManaged);
    assert_eq!(customer.ownership, "customer_infrastructure");
    assert_eq!(customer.operator, "Customer");
    assert_eq!(customer.billing_start, "on_workspace_ready");
    assert_eq!(customer.seller, "General Bots");
}

#[test]
fn customer_managed_missing_prerequisites_start_in_needs_attention() {
    let catalog = fixed_catalog(DeploymentMode::CustomerManaged);
    let mut req = request(DeploymentMode::CustomerManaged);
    req.customer_managed_readiness = Some(CustomerManagedReadiness {
        prerequisites_checked: true,
        missing_prerequisites: vec!["network ingress not reachable".to_string()],
        notes: None,
    });
    let validated = catalog
        .validate_configured_order(&req.to_order_request(), &["customer".to_string()])
        .expect("order evaluation");
    let row = build_deployment(Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4(), &req, validated, now());
    assert_eq!(row.status, "needs_attention");
    assert_eq!(
        row.config["missing_prerequisites"][0],
        serde_json::json!("network ingress not reachable")
    );
}

#[test]
fn deployment_states_follow_the_ordered_job_flow() {
    assert_eq!(
        transition_state(DeploymentState::Requested, DeploymentAction::Approve).expect("approve"),
        DeploymentState::Approved
    );
    assert_eq!(
        transition_state(DeploymentState::Approved, DeploymentAction::BeginProvisioning)
            .expect("provision"),
        DeploymentState::Provisioning
    );
    assert_eq!(
        transition_state(DeploymentState::Provisioning, DeploymentAction::BeginValidation)
            .expect("validate"),
        DeploymentState::Validating
    );
    assert_eq!(
        transition_state(DeploymentState::Validating, DeploymentAction::CompleteValidation)
            .expect("ready"),
        DeploymentState::Ready
    );
    assert!(transition_state(DeploymentState::Requested, DeploymentAction::CompleteValidation).is_err());
    assert!(transition_state(DeploymentState::Requested, DeploymentAction::BeginProvisioning).is_err());
}

#[test]
fn managed_provisioning_requires_the_payment_and_approval_gate() {
    assert!(matches!(
        can_start_provisioning(DeploymentMode::ProviderManaged, ProvisioningGate::Pending),
        Err(DeploymentError::PaymentOrApprovalGateRequired)
    ));
    assert!(can_start_provisioning(
        DeploymentMode::ProviderManaged,
        ProvisioningGate::ApprovedAndPaid
    )
    .is_ok());
}

#[test]
fn customer_managed_never_provisions_infrastructure() {
    assert!(matches!(
        can_start_provisioning(
            DeploymentMode::CustomerManaged,
            ProvisioningGate::ApprovedAndPaid
        ),
        Err(DeploymentError::CustomerManagedDoesNotProvisionInfrastructure)
    ));
}

#[test]
fn ready_requires_all_validation_checks() {
    let mut row = deployment(DeploymentMode::ProviderManaged);
    apply_deployment_transition(&mut row, DeploymentAction::Approve, "admin", None, now()).expect("approve");
    apply_deployment_transition(&mut row, DeploymentAction::BeginProvisioning, "system", None, now())
        .expect("provision");
    apply_deployment_transition(&mut row, DeploymentAction::BeginValidation, "system", None, now())
        .expect("validate");
    row.infrastructure_ready = true;
    let failed = apply_validation_result(
        &mut row,
        ValidationChecks {
            health_ok: true,
            ownership_ok: false,
            routing_ok: true,
        },
        "system",
        now(),
    )
    .expect_err("ownership check failed");
    assert!(matches!(failed, DeploymentError::ValidationFailed(_)));
    assert_eq!(row.status, "needs_attention");
    assert!(!row.workspace_ready);
    assert!(row.validated_at.is_none());

    apply_deployment_transition(&mut row, DeploymentAction::ResumeValidation, "system", None, now())
        .expect("resume");
    apply_validation_result(
        &mut row,
        ValidationChecks {
            health_ok: true,
            ownership_ok: true,
            routing_ok: true,
        },
        "system",
        now(),
    )
    .expect("ready");
    assert_eq!(row.status, "ready");
    assert!(row.infrastructure_ready);
    assert!(row.workspace_ready);
    assert_eq!(row.validated_at, Some(now()));
}

#[test]
fn a_failed_revalidation_clears_the_previous_ready_stamp() {
    let mut row = deployment(DeploymentMode::ProviderManaged);
    apply_deployment_transition(&mut row, DeploymentAction::Approve, "admin", None, now())
        .expect("approve");
    apply_deployment_transition(&mut row, DeploymentAction::BeginProvisioning, "system", None, now())
        .expect("provision");
    apply_deployment_transition(&mut row, DeploymentAction::BeginValidation, "system", None, now())
        .expect("validate");
    apply_validation_result(
        &mut row,
        ValidationChecks {
            health_ok: true,
            ownership_ok: true,
            routing_ok: true,
        },
        "system",
        now(),
    )
    .expect("ready");
    assert_eq!(row.validated_at, Some(now()));

    apply_deployment_transition(&mut row, DeploymentAction::NeedsAttention, "system", None, now())
        .expect("flag attention");
    apply_deployment_transition(&mut row, DeploymentAction::ResumeValidation, "system", None, now())
        .expect("resume validation");
    let failed = apply_validation_result(
        &mut row,
        ValidationChecks {
            health_ok: true,
            ownership_ok: true,
            routing_ok: false,
        },
        "system",
        now(),
    )
    .expect_err("routing regressed");
    assert!(matches!(failed, DeploymentError::ValidationFailed(_)));
    assert_eq!(row.status, "needs_attention");
    assert!(!row.workspace_ready);
    assert!(row.validated_at.is_none());
}

#[test]
fn cleanup_is_only_allowed_for_owned_unused_resources_with_approval() {
    assert!(cleanup_authorized(
        DeploymentOwnership::ProviderDedicated,
        true,
        true,
        true
    )
    .is_ok());
    assert!(cleanup_authorized(
        DeploymentOwnership::ProviderDedicated,
        true,
        true,
        false
    )
    .is_err());
    assert!(cleanup_authorized(
        DeploymentOwnership::ProviderDedicated,
        true,
        false,
        true
    )
    .is_err());
    assert!(cleanup_authorized(
        DeploymentOwnership::ProviderDedicated,
        false,
        true,
        true
    )
    .is_err());
    assert!(cleanup_authorized(
        DeploymentOwnership::CustomerInfrastructure,
        true,
        true,
        true
    )
    .is_err());
}

#[test]
fn retry_reconciles_an_existing_external_resource_before_creating_another() {
    assert_eq!(
        reconcile_external_resource(Some("i-123"), Some("i-123")).expect("reuse"),
        ExternalResourceResolution::Reuse("i-123".to_string())
    );
    assert!(matches!(
        reconcile_external_resource(Some("i-123"), Some("i-999")),
        Err(DeploymentError::ExternalResourceMismatch { .. })
    ));
    assert!(matches!(
        reconcile_external_resource(Some("i-123"), None),
        Err(DeploymentError::ExternalResourceMissing(_))
    ));
    assert_eq!(
        reconcile_external_resource(None, None).expect("create"),
        ExternalResourceResolution::CreateNew
    );
    assert_eq!(
        reconcile_external_resource(None, Some("i-discovered")).expect("adopt observed"),
        ExternalResourceResolution::Reuse("i-discovered".to_string())
    );
}

#[test]
fn transitions_append_a_support_trail() {
    let mut row = deployment(DeploymentMode::ProviderManaged);
    let before = row.support_trail.as_array().map_or(0, |items| items.len());
    apply_deployment_transition(&mut row, DeploymentAction::Approve, "admin", Some("paid"), now())
        .expect("approve");
    let after = row.support_trail.as_array().map_or(0, |items| items.len());
    assert_eq!(after, before + 1);
    assert_eq!(
        row.support_trail[after - 1]["action"],
        serde_json::json!("approve")
    );
}

#[test]
fn purchase_modes_and_deployment_modes_round_trip_their_db_strings() {
    for mode in [PurchaseMode::RequestQuote, PurchaseMode::FixedOrder] {
        assert_eq!(PurchaseMode::parse(mode.as_str()), Some(mode));
    }
    for mode in [DeploymentMode::ProviderManaged, DeploymentMode::CustomerManaged] {
        assert_eq!(DeploymentMode::parse(mode.as_str()), Some(mode));
    }
    for state in [
        DeploymentState::Requested,
        DeploymentState::Approved,
        DeploymentState::Provisioning,
        DeploymentState::Validating,
        DeploymentState::Ready,
        DeploymentState::NeedsAttention,
        DeploymentState::CleanedUp,
    ] {
        assert_eq!(DeploymentState::parse(state.as_str()), Some(state));
    }
}

#[test]
fn fixed_order_request_conversion_keeps_explicit_modes() {
    let catalog = fixed_catalog(DeploymentMode::ProviderManaged);
    let req = request(DeploymentMode::ProviderManaged);
    let order = req.to_order_request();
    assert!(matches!(
        catalog.validate_configured_order(&order, &[]),
        Ok(_)
    ));
    let quote_only = ConfiguredOrderRequest {
        purchase_mode: PurchaseMode::RequestQuote,
        ..order
    };
    assert!(matches!(
        catalog.validate_configured_order(&quote_only, &[]),
        Err(OfferValidationError::NotAConfiguredOrder { .. })
    ));
}

#[test]
fn deployment_keeps_quote_request_and_workspace_links() {
    let catalog = fixed_catalog(DeploymentMode::ProviderManaged);
    let mut req = request(DeploymentMode::ProviderManaged);
    let quote_request_id = Uuid::from_u128(700);
    let workspace_id = Uuid::from_u128(701);
    req.quote_request_id = Some(quote_request_id);
    req.workspace_id = Some(workspace_id);
    let validated = catalog
        .validate_configured_order(&req.to_order_request(), &["customer".to_string()])
        .expect("validated order");
    let row = build_deployment(
        Uuid::from_u128(702),
        Uuid::from_u128(703),
        Uuid::from_u128(704),
        &req,
        validated,
        now(),
    );
    assert_eq!(row.quote_request_id, Some(quote_request_id));
    assert_eq!(row.workspace_id, Some(workspace_id));
    assert_eq!(row.purchase_mode, "fixed_order");
    assert_eq!(row.deployment_mode, "provider_managed");
}
