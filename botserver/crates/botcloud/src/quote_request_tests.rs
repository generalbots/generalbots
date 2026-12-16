use super::*;
use botbilling::private_cloud::default_private_cloud_catalog;
use chrono::TimeZone;

fn now() -> DateTime<Utc> {
    Utc.with_ymd_and_hms(2026, 12, 16, 12, 0, 0)
        .single()
        .expect("timestamp")
}

fn input(deployment_mode: DeploymentMode) -> SubmitQuoteRequest {
    SubmitQuoteRequest {
        offer_id: if deployment_mode == DeploymentMode::ProviderManaged {
            "private-cloud-provider-managed".to_string()
        } else {
            "private-cloud-customer-managed".to_string()
        },
        deployment_mode,
        contact_name: "Ada Lovelace".to_string(),
        contact_email: "ada@example.com".to_string(),
        company: Some("Analytical Engine Ltd".to_string()),
        region: "eu".to_string(),
        capacity: Some("8 workspaces".to_string()),
        data_residency: Some("EU".to_string()),
        network_requirements: None,
        notes: Some("Need SSO".to_string()),
        contact_consent: true,
        idempotency_key: Some("retry-1".to_string()),
    }
}

#[test]
fn quote_request_is_trackable_with_owner_reference_and_status() {
    let catalog = default_private_cloud_catalog();
    let id = Uuid::parse_str("6ba7b810-9dad-11d1-80b4-00c04fd430c8").expect("uuid");
    let org = Uuid::parse_str("11111111-1111-1111-1111-111111111111").expect("uuid");
    let branch = Uuid::parse_str("22222222-2222-2222-2222-222222222222").expect("uuid");
    let row = build_quote_request(id, org, branch, &input(DeploymentMode::ProviderManaged), &catalog, now())
        .expect("quote request");
    assert_eq!(row.provider, "General Bots");
    assert_eq!(row.seller, "General Bots");
    assert_eq!(row.owner, "provider:general-bots");
    assert!(row.reference.starts_with("PCQ-"));
    assert_eq!(row.reference, quote_reference(id));
    assert_eq!(row.status, "submitted");
    assert_eq!(row.purchase_mode, "request_quote");
    assert_eq!(row.billing_quote_id, None);
    assert!(row.contact_consent);
    assert!(!quote_request_creates_charge_or_order());
}

#[test]
fn customer_managed_quote_request_is_accepted_without_enabling_provisioning() {
    let catalog = default_private_cloud_catalog();
    let row = build_quote_request(
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        &input(DeploymentMode::CustomerManaged),
        &catalog,
        now(),
    )
    .expect("quote request");
    assert_eq!(row.provider, "Customer infrastructure");
    assert_eq!(row.seller, "General Bots");
    assert_eq!(row.deployment_mode, "customer_managed");
}

#[test]
fn a_quote_request_without_contact_consent_is_refused() {
    let catalog = default_private_cloud_catalog();
    let mut bad = input(DeploymentMode::ProviderManaged);
    bad.contact_consent = false;
    let err = build_quote_request(
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        &bad,
        &catalog,
        now(),
    )
    .expect_err("consent required");
    assert!(matches!(err, QuoteRequestError::ConsentRequired));
}

#[test]
fn a_quote_request_with_a_disabled_mode_or_region_is_refused() {
    let catalog = default_private_cloud_catalog();
    let mut wrong_mode = input(DeploymentMode::ProviderManaged);
    wrong_mode.offer_id = "private-cloud-customer-managed".to_string();
    assert!(matches!(
        build_quote_request(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            &wrong_mode,
            &catalog,
            now()
        ),
        Err(QuoteRequestError::Offer(_))
    ));
    let mut bad_region = input(DeploymentMode::ProviderManaged);
    bad_region.region = "ap".to_string();
    assert!(matches!(
        build_quote_request(
            Uuid::new_v4(),
            Uuid::new_v4(),
            Uuid::new_v4(),
            &bad_region,
            &catalog,
            now()
        ),
        Err(QuoteRequestError::Offer(_))
    ));
}

#[test]
fn invalid_contact_email_and_missing_contact_name_are_rejected() {
    let catalog = default_private_cloud_catalog();
    let mut bad_email = input(DeploymentMode::ProviderManaged);
    bad_email.contact_email = "not-an-email".to_string();
    assert!(matches!(
        build_quote_request(Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4(), &bad_email, &catalog, now()),
        Err(QuoteRequestError::Validation(_))
    ));
    let mut no_name = input(DeploymentMode::ProviderManaged);
    no_name.contact_name = "   ".to_string();
    assert!(matches!(
        build_quote_request(Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4(), &no_name, &catalog, now()),
        Err(QuoteRequestError::Validation(_))
    ));
}

#[test]
fn malformed_contact_emails_are_rejected() {
    let catalog = default_private_cloud_catalog();
    for email in [
        "a@b@c.com",
        "a@b..com",
        "a@-b.com",
        "a@b-.com",
        "a@b",
        "a@.com",
        "a b@c.com",
        ".a@b.com",
    ] {
        let mut bad = input(DeploymentMode::ProviderManaged);
        bad.contact_email = email.to_string();
        assert!(
            matches!(
                build_quote_request(
                    Uuid::new_v4(),
                    Uuid::new_v4(),
                    Uuid::new_v4(),
                    &bad,
                    &catalog,
                    now()
                ),
                Err(QuoteRequestError::Validation(_))
            ),
            "`{email}` must be refused"
        );
    }
}

#[test]
fn a_retried_submission_normalizes_the_same_idempotency_key() {
    let catalog = default_private_cloud_catalog();
    let mut retried = input(DeploymentMode::ProviderManaged);
    retried.idempotency_key = Some("  retry-1  ".to_string());
    let first = build_quote_request(Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4(), &input(DeploymentMode::ProviderManaged), &catalog, now()).expect("first");
    let second = build_quote_request(Uuid::new_v4(), Uuid::new_v4(), Uuid::new_v4(), &retried, &catalog, now()).expect("second");
    assert_eq!(first.idempotency_key, second.idempotency_key);
}

#[test]
fn quote_request_transitions_are_typed_and_terminal_states_stay_closed() {
    assert_eq!(
        transition_status(QuoteRequestStatus::Submitted, QuoteRequestAction::StartReview)
            .expect("review"),
        QuoteRequestStatus::InReview
    );
    assert_eq!(
        transition_status(QuoteRequestStatus::InReview, QuoteRequestAction::MarkQuoted)
            .expect("quoted"),
        QuoteRequestStatus::Quoted
    );
    assert_eq!(
        transition_status(QuoteRequestStatus::Submitted, QuoteRequestAction::Withdraw)
            .expect("withdraw"),
        QuoteRequestStatus::Withdrawn
    );
    assert!(transition_status(QuoteRequestStatus::Submitted, QuoteRequestAction::MarkQuoted).is_err());
    assert!(transition_status(QuoteRequestStatus::Closed, QuoteRequestAction::StartReview).is_err());
    assert!(transition_status(QuoteRequestStatus::Withdrawn, QuoteRequestAction::Close).is_err());
}

#[test]
fn applying_a_transition_updates_status_and_timestamp() {
    let catalog = default_private_cloud_catalog();
    let mut row = build_quote_request(
        Uuid::new_v4(),
        Uuid::new_v4(),
        Uuid::new_v4(),
        &input(DeploymentMode::ProviderManaged),
        &catalog,
        now(),
    )
    .expect("quote");
    let later = now() + chrono::Duration::minutes(5);
    apply_status_transition(&mut row, QuoteRequestAction::StartReview, later).expect("review");
    assert_eq!(row.status, "in_review");
    assert_eq!(row.updated_at, later);
}

#[test]
fn deployment_mode_serde_uses_snake_case() {
    let parsed: DeploymentMode = serde_json::from_str("\"customer_managed\"").expect("mode");
    assert_eq!(parsed, DeploymentMode::CustomerManaged);
    assert_eq!(DeploymentMode::ProviderManaged.as_str(), "provider_managed");
}
