use super::*;
use chrono::TimeZone;

fn uuid(n: u128) -> Uuid {
    Uuid::from_u128(n)
}

fn provider(
    id: Uuid,
    handle: &str,
    status: ProviderStatus,
    opted_in: bool,
    domain: Option<&str>,
) -> StorefrontProviderRecord {
    StorefrontProviderRecord {
        id,
        installation_id: local_installation_id(),
        handle: handle.to_string(),
        display_name: format!("{handle} display"),
        status,
        opted_in,
        trading_name: format!("{handle} trading"),
        supported_languages: vec!["en".to_string(), "pt-br".to_string()],
        region: "br-south".to_string(),
        service_mode: "managed".to_string(),
        support_channel: "https://support.example/help".to_string(),
        seller_terms_url: "https://terms.example/seller".to_string(),
        seller_terms_version: "2026-12".to_string(),
        verified_domains: domain.into_iter().map(str::to_string).collect(),
    }
}

fn offer(
    id: Uuid,
    provider_id: Uuid,
    handle: &str,
    status: &str,
    price_cents: i64,
    currency: &str,
    period: &str,
    revision: i64,
) -> StorefrontOfferRecord {
    StorefrontOfferRecord {
        id,
        provider_id,
        handle: handle.to_string(),
        display_name: format!("{handle} offer"),
        status: status.to_string(),
        price_cents,
        currency: currency.to_string(),
        billing_period: period.to_string(),
        revision,
    }
}

fn fixture() -> StorefrontCatalog {
    let alpha = provider(uuid(1), "alpha", ProviderStatus::Active, true, Some("alpha.example"));
    let beta = provider(uuid(2), "beta", ProviderStatus::Active, true, Some("beta.example"));
    let paused = provider(uuid(3), "paused", ProviderStatus::Paused, true, Some("paused.example"));
    let unlisted = provider(uuid(4), "unlisted", ProviderStatus::Active, false, Some("unlisted.example"));
    StorefrontCatalog {
        installation_id: local_installation_id(),
        providers: vec![alpha, beta, paused, unlisted],
        offers: vec![
            offer(uuid(101), uuid(1), "standard-monthly", "published", 1990, "usd", "monthly", 2),
            offer(uuid(102), uuid(1), "legacy", "archived", 990, "usd", "monthly", 1),
            offer(uuid(103), uuid(1), "draft-offer", "draft", 1090, "usd", "monthly", 1),
            offer(uuid(201), uuid(2), "standard-monthly", "published", 3990, "eur", "monthly", 5),
            offer(uuid(202), uuid(2), "standard-yearly", "published", 39900, "eur", "yearly", 3),
        ],
    }
}

#[test]
fn products_public_offer_maps_to_the_shared_storefront_offer_revision() {
    let public = botbilling::commerce::PublicOffer {
        offer_code: "standard-monthly".into(),
        revision: 4,
        public_name: "Standard".into(),
        public_benefits: vec!["Chat".into()],
        sku: "standard".into(),
        entitlement_plan: "standard".into(),
        interval: BillingPeriod::Yearly,
        currency: "eur".into(),
        unit_amount_minor: 3999,
        tax_basis: "exclusive".into(),
        trial_days: 14,
        included_allowances: vec![],
        allowed_addons: vec![],
        fulfillment_mode: botbilling::commerce::FulfillmentMode::Provisioned,
        effective_from: Utc.with_ymd_and_hms(2026, 12, 1, 0, 0, 0).single().expect("timestamp"),
        effective_until: None,
        availability: botbilling::commerce::OfferAvailability::Available,
    };
    let record = public_offer_to_storefront(uuid(1), uuid(101), public);
    assert_eq!(record.id, uuid(101));
    assert_eq!(record.provider_id, uuid(1));
    assert_eq!(record.handle, "standard-monthly");
    assert_eq!(record.display_name, "Standard");
    assert_eq!(record.status, "published");
    assert_eq!(record.price_cents, 3999);
    assert_eq!(record.currency, "EUR");
    assert_eq!(record.billing_period, "yearly");
    assert_eq!(record.revision, 4);
}

#[test]
fn products_offer_codes_become_collision_safe_public_handles() {
    assert_eq!(storefront_offer_handle("standard-monthly"), "standard-monthly");
    let spaced = storefront_offer_handle("Standard Monthly");
    let underscored = storefront_offer_handle("Standard_Monthly");
    assert!(normalize_public_handle(&spaced).is_ok());
    assert!(normalize_public_handle(&underscored).is_ok());
    assert_ne!(spaced, underscored);
    let long = storefront_offer_handle(&"Very Long Offer Code ".repeat(12));
    assert!(long.len() <= 120);
    assert!(normalize_public_handle(&long).is_ok());
}

#[test]
fn public_directory_lists_only_active_opted_in_providers_without_internal_keys() {
    let catalog = fixture();
    let public = catalog.public_catalog();
    let handles: Vec<&str> = public.providers.iter().map(|p| p.handle.as_str()).collect();
    assert_eq!(handles, vec!["alpha", "beta"]);
    assert!(public.multi_seller);
    assert_eq!(public.single_provider_handle, None);
    let alpha = public
        .providers
        .iter()
        .find(|provider| provider.handle == "alpha")
        .expect("alpha listed");
    assert_eq!(alpha.trading_name, "alpha trading");
    assert_eq!(
        alpha.supported_languages,
        vec!["en".to_string(), "pt-br".to_string()]
    );
    assert_eq!(alpha.region, "br-south");
    assert_eq!(alpha.service_mode, "managed");
    assert_eq!(alpha.support_channel, "https://support.example/help");
    assert_eq!(alpha.seller_terms_url, "https://terms.example/seller");
    assert_eq!(alpha.verified_domains, vec!["alpha.example".to_string()]);
    assert_eq!(alpha.price_basis, vec!["USD/monthly".to_string()]);

    let json = serde_json::to_string(&public).expect("public json");
    assert!(!json.contains("operating_org"));
    assert!(!json.contains("commercial_branch"));
    assert!(!json.contains("customer"));
    assert!(!json.contains("paused"));
    assert!(!json.contains("unlisted"));
    assert!(!json.contains(&uuid(1).to_string()));
}

#[test]
fn verified_origin_resolves_and_a_conflicting_provider_hint_requires_correction() {
    let catalog = fixture();
    let resolved = resolve_entry(
        &catalog,
        &EntryHint {
            host: Some("alpha.example".into()),
            provider: Some("alpha".into()),
            offer: Some("standard-monthly".into()),
            offer_revision: Some(2),
            term: Some("monthly".into()),
            locale: Some("pt-BR".into()),
        },
    )
    .expect("verified origin resolves");
    assert_eq!(
        resolved,
        EntryResolution::Resolved {
            provider_handle: "alpha".into(),
            offer_handle: Some("standard-monthly".into()),
            offer_revision: Some(2),
            term: "monthly".into(),
            locale: "pt-br".into(),
            single_provider: false,
            requires_review: false,
        }
    );

    let conflict = resolve_entry(
        &catalog,
        &EntryHint {
            host: Some("alpha.example".into()),
            provider: Some("beta".into()),
            ..EntryHint::default()
        },
    )
    .expect_err("conflicting hint must not switch seller");
    assert_eq!(conflict.code, StorefrontErrorCode::ProviderConflict);
    assert!(conflict.correction_required);
    assert_eq!(conflict.provider_handle.as_deref(), Some("alpha"));
    assert_eq!(conflict.requested_provider_handle.as_deref(), Some("beta"));

    let paused = resolve_entry(
        &catalog,
        &EntryHint {
            host: Some("paused.example".into()),
            ..EntryHint::default()
        },
    )
    .expect_err("paused provider not sellable");
    assert_eq!(paused.code, StorefrontErrorCode::ProviderUnavailable);
    assert_eq!(paused.provider_handle.as_deref(), Some("paused"));

    let unlisted = resolve_entry(
        &catalog,
        &EntryHint {
            host: Some("unlisted.example".into()),
            ..EntryHint::default()
        },
    )
    .expect_err("editorial/opted-out provider not public");
    assert_eq!(unlisted.code, StorefrontErrorCode::ProviderUnavailable);
}

#[test]
fn neutral_multi_seller_entry_requires_a_choice_and_single_seller_is_identified() {
    let catalog = fixture();
    let choice = resolve_entry(&catalog, &EntryHint::default()).expect("neutral entry");
    assert_eq!(
        choice,
        EntryResolution::ChoiceRequired {
            providers: vec!["alpha".into(), "beta".into()],
        }
    );

    let mut single = fixture();
    single.providers.retain(|provider| provider.handle == "alpha");
    let resolved = resolve_entry(&single, &EntryHint::default()).expect("single provider");
    match resolved {
        EntryResolution::Resolved {
            provider_handle,
            single_provider,
            ..
        } => {
            assert_eq!(provider_handle, "alpha");
            assert!(single_provider);
        }
        other => panic!("unexpected resolution: {other:?}"),
    }

    let legacy = resolve_entry(
        &single,
        &EntryHint {
            offer: Some("standard-monthly".into()),
            ..EntryHint::default()
        },
    )
    .expect("legacy single-seller offer link");
    assert_eq!(legacy.provider_handle(), Some("alpha"));
}

#[test]
fn unknown_paused_or_obsolete_offer_stays_inside_the_chosen_provider() {
    let catalog = fixture();
    for offer in ["does-not-exist", "legacy", "draft-offer"] {
        let error = resolve_entry(
            &catalog,
            &EntryHint {
                provider: Some("alpha".into()),
                offer: Some(offer.into()),
                ..EntryHint::default()
            },
        )
        .expect_err("offer must fail");
        assert_eq!(error.code, StorefrontErrorCode::OfferUnavailable, "{offer}");
        assert_eq!(error.provider_handle.as_deref(), Some("alpha"), "{offer}");
        assert!(error.choose_another_offer, "{offer}");
        assert!(!error.correction_required, "{offer}");
        assert_ne!(error.provider_handle.as_deref(), Some("beta"), "{offer}");
    }

    let stale = resolve_entry(
        &catalog,
        &EntryHint {
            provider: Some("alpha".into()),
            offer: Some("standard-monthly".into()),
            offer_revision: Some(1),
            ..EntryHint::default()
        },
    )
    .expect_err("stale revision rejected");
    assert_eq!(stale.code, StorefrontErrorCode::OfferRevisionStale);
    assert_eq!(stale.provider_handle.as_deref(), Some("alpha"));
    assert_eq!(stale.current_revision, Some(2));
    assert!(stale.requires_review);

    let wrong_term = resolve_entry(
        &catalog,
        &EntryHint {
            provider: Some("alpha".into()),
            offer: Some("standard-monthly".into()),
            term: Some("yearly".into()),
            ..EntryHint::default()
        },
    )
    .expect_err("term must match offer");
    assert_eq!(wrong_term.code, StorefrontErrorCode::OfferUnavailable);
    assert_eq!(wrong_term.provider_handle.as_deref(), Some("alpha"));
    assert!(wrong_term.choose_another_offer);
}

#[test]
fn switching_seller_clears_offer_price_and_promotion_together() {
    let changed = selection_transition(Some("alpha"), Some("standard-monthly"), "beta", None);
    assert!(changed.provider_changed);
    assert!(changed.offer_changed);
    assert!(changed.requires_review);
    assert!(changed.cleared_offer);
    assert!(changed.cleared_price);
    assert!(changed.cleared_promotion);

    let offer_changed = selection_transition(
        Some("alpha"),
        Some("standard-monthly"),
        "alpha",
        Some("standard-yearly"),
    );
    assert!(!offer_changed.provider_changed);
    assert!(offer_changed.offer_changed);
    assert!(offer_changed.requires_review);
    assert!(!offer_changed.cleared_offer);
    assert!(!offer_changed.cleared_price);
    assert!(!offer_changed.cleared_promotion);

    let same = selection_transition(Some("alpha"), Some("standard-monthly"), "alpha", Some("standard-monthly"));
    assert!(!same.requires_review);
    assert!(!same.offer_changed);
}

#[test]
fn selection_token_is_signed_expiring_and_tamper_is_typed() {
    let secret = b"unit-test-storefront-secret";
    let now = Utc.with_ymd_and_hms(2026, 12, 16, 12, 0, 0).single().expect("timestamp");
    let id = uuid(900);
    let expires = now + Duration::seconds(300);
    let token = sign_selection_token(id, expires, secret).expect("sign");
    let verified = verify_selection_token(&token, secret, now).expect("verify");
    assert_eq!(verified.selection_id, id);
    assert_eq!(verified.expires_at, expires);

    let wrong_secret = verify_selection_token(&token, b"other-secret", now).expect_err("wrong key");
    assert_eq!(wrong_secret.code, StorefrontErrorCode::InvalidContext);

    let mut tampered = token.clone();
    let last = tampered.pop().unwrap();
    tampered.push(if last == 'A' { 'B' } else { 'A' });
    let tampered_err = verify_selection_token(&tampered, secret, now).expect_err("tampered");
    assert_eq!(tampered_err.code, StorefrontErrorCode::InvalidContext);

    let expired = verify_selection_token(&token, secret, now + Duration::seconds(301))
        .expect_err("expired");
    assert_eq!(expired.code, StorefrontErrorCode::ExpiredContext);
    assert!(expired.requires_review);

    let malformed = verify_selection_token("v1.not-a-uuid.1.sig", secret, now)
        .expect_err("malformed");
    assert_eq!(malformed.code, StorefrontErrorCode::InvalidContext);

    let empty_secret = sign_selection_token(id, expires, b"").expect_err("no key");
    assert_eq!(empty_secret.code, StorefrontErrorCode::InternalError);
}

#[test]
fn cookies_are_httponly_secure_flow_bound_and_domain_scoped_only_under_trusted_parent() {
    let now = Utc.with_ymd_and_hms(2026, 12, 16, 12, 0, 0).single().expect("timestamp");
    let expires = now + Duration::seconds(STOREFRONT_SELECTION_TTL_SECONDS);
    let scoped = selection_cookie_header("TOKEN", expires, Some("login.generalbots.org"), now)
        .expect("cookie")
        .to_str()
        .unwrap()
        .to_string();
    assert!(scoped.starts_with("gb-storefront-selection=TOKEN; Path=/;"));
    assert!(scoped.contains("Max-Age=1800"));
    assert!(scoped.contains("HttpOnly"));
    assert!(scoped.contains("Secure"));
    assert!(scoped.contains("SameSite=Lax"));
    assert!(scoped.contains("Domain=.generalbots.org"));

    let foreign = selection_cookie_header("TOKEN", expires, Some("evilgeneralbots.org"), now)
        .expect("cookie")
        .to_str()
        .unwrap()
        .to_string();
    assert!(!foreign.contains("Domain="), "{foreign}");

    let flow = flow_cookie_header("FLOW", Some("login.generalbots.org"))
        .expect("flow cookie")
        .to_str()
        .unwrap()
        .to_string();
    assert!(flow.starts_with("gb-storefront-flow=FLOW; Path=/;"));
    assert!(flow.contains("HttpOnly"));
    assert!(flow.contains("Secure"));
    assert!(flow.contains("SameSite=Lax"));
    assert!(flow.contains("Domain=.generalbots.org"));

    let cleared = clearing_selection_cookie_headers(Some("login.generalbots.org"));
    assert_eq!(cleared.len(), 2);
    assert!(cleared
        .iter()
        .all(|value| value.to_str().unwrap().contains("Max-Age=0")));
    assert!(cleared
        .iter()
        .any(|value| value.to_str().unwrap().contains("Domain=.generalbots.org")));

    let mut headers = HeaderMap::new();
    headers.insert(
        header::COOKIE,
        HeaderValue::from_static("theme=dark; gb-storefront-selection=SEL; gb-storefront-flow=FLOW"),
    );
    assert_eq!(
        cookie_value(&headers, STOREFRONT_SELECTION_COOKIE).as_deref(),
        Some("SEL")
    );
    assert_eq!(
        cookie_value(&headers, STOREFRONT_FLOW_COOKIE).as_deref(),
        Some("FLOW")
    );
    assert_ne!(hash_flow_token("FLOW-A"), hash_flow_token("FLOW-B"));
}

#[test]
fn signup_recheck_refuses_silent_seller_or_offer_switch() {
    let now = Utc.with_ymd_and_hms(2026, 12, 16, 12, 0, 0).single().expect("timestamp");
    let selection = ValidatedSelection {
        id: uuid(50),
        installation_id: local_installation_id(),
        provider_id: uuid(1),
        offer_id: Some(uuid(101)),
        provider_handle: "alpha".into(),
        offer_handle: Some("standard-monthly".into()),
        offer_revision: Some(2),
        locale: "en".into(),
        currency: "USD".into(),
        term: "monthly".into(),
        price_basis: "USD/monthly".into(),
        approved_destination: "/signup?locale=en&offer=standard-monthly&provider=alpha".into(),
        expires_at: now + Duration::seconds(300),
        requires_review: false,
    };
    assert!(recheck_selection_for_signup(&selection, Some("alpha"), Some("standard-monthly")).is_ok());

    let conflict = recheck_selection_for_signup(&selection, Some("beta"), None)
        .expect_err("different seller must fail");
    assert_eq!(conflict.code, StorefrontErrorCode::ProviderConflict);
    assert!(conflict.correction_required);
    assert!(conflict.requires_review);
    assert_eq!(conflict.provider_handle.as_deref(), Some("alpha"));
    assert_eq!(conflict.requested_provider_handle.as_deref(), Some("beta"));

    let offer_mismatch = recheck_selection_for_signup(&selection, Some("alpha"), Some("standard-yearly"))
        .expect_err("different offer must fail");
    assert_eq!(offer_mismatch.code, StorefrontErrorCode::SelectionMismatch);
    assert!(offer_mismatch.requires_review);
    assert_eq!(offer_mismatch.provider_handle.as_deref(), Some("alpha"));
}

#[test]
fn share_links_handoffs_and_returns_never_carry_redirects_or_auth_material() {
    let link = build_share_link(
        "https://login.generalbots.org",
        "alpha",
        Some("standard-monthly"),
        Some("pt-BR"),
    )
    .expect("share link");
    assert_eq!(
        link,
        "https://login.generalbots.org/signup?provider=alpha&offer=standard-monthly&locale=pt-br"
    );

    for bad_origin in [
        "http://login.generalbots.org",
        "https://user:pass@login.generalbots.org",
        "https://login.generalbots.org/cloud",
        "https://login.generalbots.org?redirect=https://evil.example",
        "javascript:alert(1)",
    ] {
        let error = build_share_link(bad_origin, "alpha", None, None).expect_err(bad_origin);
        assert_eq!(error.code, StorefrontErrorCode::UnsupportedOrigin, "{bad_origin}");
    }

    assert!(safe_return_path("/signup?provider=alpha&offer=standard-monthly&email=a%40b&token=secret&price=1&redirect=https://evil.example").is_some());
    let filtered = safe_return_path("/signup?provider=alpha&offer=standard-monthly&email=a%40b&token=secret&price=1&redirect=https://evil.example")
        .unwrap();
    assert!(filtered.contains("provider=alpha"));
    assert!(filtered.contains("offer=standard-monthly"));
    assert!(!filtered.contains("email"));
    assert!(!filtered.contains("token"));
    assert!(!filtered.contains("price"));
    assert!(!filtered.contains("redirect"));

    for bad_path in [
        "https://evil.example/signup",
        "//evil.example/signup",
        "/\\evil.example",
        "/signup\r\nX-Injected: 1",
        "/cloud/../admin",
        "/admin",
        "signup",
    ] {
        assert!(safe_return_path(bad_path).is_none(), "{bad_path}");
    }

    let destination = approved_destination_for(
        Some("/signup?provider=beta&offer=old&plan=team&token=secret&promo=FREE"),
        "alpha",
        Some("standard-monthly"),
        "pt-br",
    )
    .expect("approved destination");
    assert!(destination.starts_with("/signup?"));
    assert!(destination.contains("provider=alpha"));
    assert!(destination.contains("offer=standard-monthly"));
    assert!(destination.contains("plan=team"));
    assert!(destination.contains("locale=pt-br"));
    assert!(!destination.contains("beta"));
    assert!(!destination.contains("old"));
    assert!(!destination.contains("token"));
    assert!(!destination.contains("secret"));
    assert!(!destination.contains("promo"));
    assert!(!destination.contains("FREE"));

    let handoff = build_auth_handoff(
        "https://cloud.generalbots.org",
        "https://login.generalbots.org",
        "/signup?provider=alpha&token=secret&email=a%40b",
    )
    .expect("trusted auth handoff");
    assert_eq!(
        handoff.relationship,
        HandoffOriginRelationship::TrustedLoginOrigin
    );
    assert!(handoff.cookies_shared);
    assert!(handoff.url.starts_with("https://login.generalbots.org/signup?"));
    assert!(handoff.url.contains("provider=alpha"));
    assert!(!handoff.url.contains("token"));
    assert!(!handoff.url.contains("email"));

    let partner = build_auth_handoff(
        "https://alpha.example",
        "https://login.generalbots.org",
        "/signup?provider=alpha",
    )
    .expect("partner links to login without sharing cookies");
    assert!(!partner.cookies_shared);
    assert!(!partner.url.contains("gb-storefront"));
    assert!(!partner.url.contains("token"));

    let rejected = build_auth_handoff(
        "https://cloud.generalbots.org",
        "https://login.generalbots.org",
        "https://evil.example/signup",
    )
    .expect_err("absolute foreign target rejected");
    assert_eq!(rejected.code, StorefrontErrorCode::HandoffRejected);

    assert!(same_origin("https://login.generalbots.org", "https://login.generalbots.org/").unwrap());
    assert!(!same_origin("https://login.generalbots.org", "https://cloud.generalbots.org").unwrap());
}

#[test]
fn existing_account_ownership_wins_over_a_referral_link() {
    let wins = reconcile_existing_account(Some("alpha"), "beta", true);
    assert_eq!(
        wins,
        ExistingAccountDecision::ExistingOwnershipWins {
            account_provider_handle: "alpha".into(),
            selected_provider_handle: "beta".into(),
            offer_eligible_for_separate_purchase: true,
            separate_purchase_flow: true,
        }
    );
    let not_eligible = reconcile_existing_account(Some("alpha"), "beta", false);
    assert_eq!(
        not_eligible,
        ExistingAccountDecision::ExistingOwnershipWins {
            account_provider_handle: "alpha".into(),
            selected_provider_handle: "beta".into(),
            offer_eligible_for_separate_purchase: false,
            separate_purchase_flow: false,
        }
    );
    let same = reconcile_existing_account(Some("alpha"), "alpha", true);
    assert_eq!(
        same,
        ExistingAccountDecision::ContinueSelected {
            provider_handle: "alpha".into(),
            offer_handle: None,
        }
    );
    let new_account = reconcile_existing_account(None, "beta", true);
    assert!(matches!(new_account, ExistingAccountDecision::ContinueSelected { .. }));
}

#[test]
fn handles_locales_and_terms_reject_ambiguous_input() {
    assert_eq!(normalize_public_handle("  Example-Host ").unwrap(), "example-host");
    for bad in ["", "-bad", "bad-", "bad host", "bad/slash", "bad@example"] {
        assert_eq!(
            normalize_public_handle(bad).unwrap_err().code,
            StorefrontErrorCode::InvalidInput,
            "{bad}"
        );
    }
    assert_eq!(normalize_locale(Some("pt-BR")).unwrap(), "pt-br");
    assert_eq!(normalize_locale(None).unwrap(), "en");
    assert_eq!(normalize_term(Some("year")).unwrap(), "yearly");
    assert_eq!(normalize_term(None).unwrap(), "monthly");
    assert_eq!(
        normalize_term(Some("weekly")).unwrap_err().code,
        StorefrontErrorCode::InvalidInput
    );
}

#[test]
fn internal_errors_redact_details_and_conflicts_name_the_requested_seller() {
    let leaked = StorefrontContextError::internal("storefront providers: password=secret");
    let json = leaked.public_json();
    assert_eq!(json["error"], "internal_error");
    assert_eq!(
        json["message"],
        "The storefront service is temporarily unavailable."
    );
    assert!(!json.to_string().contains("secret"));
    assert!(!json.to_string().contains("password"));

    let conflict = resolve_entry(
        &fixture(),
        &EntryHint {
            host: Some("alpha.example".into()),
            provider: Some("beta".into()),
            ..EntryHint::default()
        },
    )
    .expect_err("host conflict");
    assert_eq!(conflict.provider_handle.as_deref(), Some("alpha"));
    assert_eq!(conflict.requested_provider_handle.as_deref(), Some("beta"));
}

#[test]
fn selection_tokens_reject_noncanonical_encodings_and_empty_secret_sources() {
    let secret = b"unit-test-storefront-secret";
    let now = Utc.with_ymd_and_hms(2026, 12, 16, 12, 0, 0).single().expect("timestamp");
    let id = uuid(900);
    let expires = now + Duration::seconds(300);
    let token = sign_selection_token(id, expires, secret).expect("sign");
    let parts: Vec<&str> = token.split('.').collect();
    assert_eq!(parts.len(), 4);

    let hyphenated = format!("v1.{}.{}.{}", id.hyphenated(), parts[2], parts[3]);
    assert_eq!(
        verify_selection_token(&hyphenated, secret, now)
            .expect_err("hyphenated id must be rejected")
            .code,
        StorefrontErrorCode::InvalidContext
    );
    let padded_expiry = format!("v1.{}.0{}.{}", parts[1], parts[2], parts[3]);
    assert_eq!(
        verify_selection_token(&padded_expiry, secret, now)
            .expect_err("padded expiry must be rejected")
            .code,
        StorefrontErrorCode::InvalidContext
    );
    let spaced = format!(" {token} ");
    assert_eq!(
        verify_selection_token(&spaced, secret, now)
            .expect_err("whitespace must be rejected")
            .code,
        StorefrontErrorCode::InvalidContext
    );
    let negative_expiry = format!("v1.{}.{}.{}", parts[1], "-1", parts[3]);
    assert_eq!(
        verify_selection_token(&negative_expiry, secret, now)
            .expect_err("negative expiry must be rejected")
            .code,
        StorefrontErrorCode::InvalidContext
    );
    assert_eq!(
        sign_selection_token(Uuid::nil(), expires, secret)
            .expect_err("nil id must be rejected")
            .code,
        StorefrontErrorCode::InvalidInput
    );

    assert_eq!(
        signing_secret_from_sources(Some(" override "), "jwt"),
        derive_signing_secret(b"override")
    );
    assert_eq!(
        signing_secret_from_sources(Some("   "), "jwt"),
        derive_signing_secret(b"jwt")
    );
    assert!(signing_secret_from_sources(None, "").is_empty());
    assert!(signing_secret_from_sources(Some(""), "   ").is_empty());
    // Hold the fallback constant so the assertion tests override selection.
    assert_ne!(
        signing_secret_from_sources(Some("override"), "jwt"),
        signing_secret_from_sources(None, "jwt")
    );
}

#[test]
fn return_paths_reject_encoded_traversal_and_opaque_tokens_are_strict() {
    for bad in [
        "/signup/%2e%2e/admin",
        "/signup/%2E%2E/admin",
        "/signup/%2fadmin",
        "/signup/%5cadmin",
        "/signup/%00",
        "/signup/anything%",
    ] {
        assert!(safe_return_path(bad).is_none(), "{bad}");
    }
    let with_encoded_query =
        safe_return_path("/signup?template=a%2Fb&provider=alpha").expect("encoded query is safe");
    assert!(
        with_encoded_query.contains("template=a%2Fb")
            || with_encoded_query.contains("template=a/b"),
        "{with_encoded_query}"
    );
    assert!(with_encoded_query.contains("provider=alpha"));

    let token = new_opaque_token();
    assert!(is_valid_opaque_token(&token));
    for bad in ["", "short", "has space", "abc/def+ghi1234567890", "abc.def1234567890"] {
        assert!(!is_valid_opaque_token(bad), "{bad}");
    }
    let too_long = "a".repeat(129);
    assert!(!is_valid_opaque_token(&too_long));
}

#[test]
fn clearing_an_offer_clears_price_and_promotion_and_empty_term_keeps_offer_period() {
    let removed = selection_transition(Some("alpha"), Some("standard-monthly"), "alpha", None);
    assert!(!removed.provider_changed);
    assert!(removed.offer_changed);
    assert!(removed.requires_review);
    assert!(removed.cleared_offer);
    assert!(removed.cleared_price);
    assert!(removed.cleared_promotion);

    let resolved = resolve_entry(
        &fixture(),
        &EntryHint {
            provider: Some("beta".into()),
            offer: Some("standard-yearly".into()),
            term: Some("   ".into()),
            ..EntryHint::default()
        },
    )
    .expect("blank term should not override the offer billing period");
    match resolved {
        EntryResolution::Resolved {
            offer_handle,
            term,
            ..
        } => {
            assert_eq!(offer_handle.as_deref(), Some("standard-yearly"));
            assert_eq!(term, "yearly");
        }
        other => panic!("unexpected resolution: {other:?}"),
    }
}

#[test]
fn revalidation_recomputes_public_offer_fields_and_rejects_unsafe_stored_state() {
    let catalog = fixture();
    let now = Utc.with_ymd_and_hms(2026, 12, 16, 12, 0, 0).single().expect("timestamp");
    let mut row = SelectionRow {
        id: uuid(50),
        installation_id: local_installation_id(),
        provider_id: uuid(1),
        provider_handle: "alpha".into(),
        offer_id: Some(uuid(101)),
        offer_handle: Some("standard-monthly".into()),
        offer_revision: Some(2),
        locale: "en".into(),
        term: "yearly".into(),
        approved_destination:
            "/signup?provider=beta&offer=old&token=secret&template=demo".into(),
        flow_hash: "flow".into(),
        token_hash: "token".into(),
        status: "active".into(),
        expires_at: now + Duration::seconds(300),
    };
    let validated =
        revalidate_selection_against_catalog(&row, &catalog).expect("valid selection row");
    assert_eq!(validated.provider_handle, "alpha");
    assert_eq!(validated.offer_handle.as_deref(), Some("standard-monthly"));
    assert_eq!(validated.currency, "USD");
    assert_eq!(validated.term, "monthly");
    assert_eq!(validated.price_basis, "USD/monthly");
    assert!(validated.approved_destination.contains("provider=alpha"));
    assert!(validated.approved_destination.contains("offer=standard-monthly"));
    assert!(validated.approved_destination.contains("template=demo"));
    assert!(!validated.approved_destination.contains("token"));
    assert!(!validated.approved_destination.contains("beta"));

    row.approved_destination = "https://evil.example/signup".into();
    assert_eq!(
        revalidate_selection_against_catalog(&row, &catalog)
            .expect_err("foreign destination must not survive revalidation")
            .code,
        StorefrontErrorCode::HandoffRejected
    );
    row.approved_destination = "/signup?provider=alpha".into();
    row.locale = "en us".into();
    assert_eq!(
        revalidate_selection_against_catalog(&row, &catalog)
            .expect_err("invalid locale must not survive revalidation")
            .code,
        StorefrontErrorCode::InvalidContext
    );
    row.locale = "en".into();
    row.installation_id = uuid(999);
    assert_eq!(
        revalidate_selection_against_catalog(&row, &catalog)
            .expect_err("foreign installation must not survive revalidation")
            .code,
        StorefrontErrorCode::InvalidContext
    );

    assert!(!handoff_cookies_shared(
        "https://user:pass@cloud.generalbots.org",
        "https://login.generalbots.org"
    ));
    assert!(!handoff_cookies_shared("not a url", "https://login.generalbots.org"));
}

#[test]
fn js_helper_hardens_paths_and_rejects_seller_response_mismatch() {
    let path = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../../botui/ui/cloud/js/storefront-context.js");
    let source = std::fs::read_to_string(&path).expect("storefront-context.js");
    assert!(source.contains("path.indexOf(\"%\") !== -1"));
    assert!(source.contains("returnedProvider !== nextProvider"));
    assert!(source.contains("returnedOffer !== nextOffer"));
    assert!(source.contains("sanitizeReturnPath(sel.approved_destination)"));
    assert!(source.contains("described.action === \"choose_provider\""));
    assert!(source.contains("described.action === \"correct_provider\""));
}

#[test]
fn storefront_routes_are_mounted_public_and_loaded_by_signup_ui() {
    let api_mod = include_str!("api/mod.rs");
    for needle in [
        "/api/cloud/storefront/providers",
        "/api/cloud/storefront/offers",
        "/api/cloud/storefront/resolve",
        "/api/cloud/storefront/context",
        "/api/cloud/storefront/context/clear",
        "/api/cloud/storefront/handoff",
        "list_storefront_providers",
        "storefront_offers",
        "resolve_storefront_entry",
        "get_storefront_context",
        "issue_storefront_context",
        "clear_storefront_context",
        "storefront_auth_handoff",
    ] {
        assert!(api_mod.contains(needle), "api/mod.rs missing {needle}");
    }

    let crate_root = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let public_routes = std::fs::read_to_string(
        crate_root.join("../botsecurity-auth/src/auth_api/public_routes.rs"),
    )
    .expect("public_routes.rs");
    for route in [
        "/api/cloud/storefront/providers",
        "/api/cloud/storefront/offers",
        "/api/cloud/storefront/resolve",
        "/api/cloud/storefront/context",
        "/api/cloud/storefront/handoff",
        "/api/cloud/storefront/context/clear",
    ] {
        assert!(
            public_routes.contains(route),
            "public_routes.rs missing {route}"
        );
    }

    let rbac = std::fs::read_to_string(
        crate_root.join("../botsecurity-auth/src/rbac_middleware/routes_public.rs"),
    )
    .expect("rbac routes_public.rs");
    for route in [
        "/api/cloud/storefront/providers",
        "/api/cloud/storefront/offers",
        "/api/cloud/storefront/resolve",
        "/api/cloud/storefront/context",
        "/api/cloud/storefront/context/clear",
        "/api/cloud/storefront/handoff",
    ] {
        assert!(rbac.contains(route), "rbac routes_public.rs missing {route}");
    }

    let csrf = std::fs::read_to_string(
        crate_root.join("../../src/main_module/server/run_axum_server_csrf_config.rs"),
    )
    .expect("csrf config");
    assert!(csrf.contains("/api/cloud/storefront/context"));
    assert!(csrf.contains("/api/cloud/storefront/context/clear"));

    let signup_html = std::fs::read_to_string(
        crate_root.join("../../../botui/ui/login/signup.html"),
    )
    .expect("signup.html");
    assert!(signup_html.contains("/cloud/js/storefront-context.js"));
    assert!(signup_html.contains("/js/signup-storefront.js"));
    assert!(signup_html.contains("id=\"signup-storefront\""));
    assert!(signup_html.contains("id=\"signup-seller\""));

    let signup_api = std::fs::read_to_string(crate_root.join("src/api/signup.rs"))
        .expect("signup.rs");
    assert!(signup_api.contains("selection_from_headers_for_signup"));
    assert!(signup_api.contains("storefront_selection_id"));
    let allocation = std::fs::read_to_string(crate_root.join("src/resume/allocation.rs"))
        .expect("allocation.rs");
    assert!(allocation.contains("revalidate_stored_selection"));
    assert!(allocation.contains("consume_selection"));

    for page in ["dashboard.html", "plans.html", "offers.html", "store.html", "checkout.html"] {
        let html = std::fs::read_to_string(
            crate_root.join("../../../botui/ui/cloud").join(page),
        )
        .expect("cloud page");
        assert!(
            html.contains("/cloud/js/storefront-context.js"),
            "{page} must load storefront-context.js"
        );
    }
}
