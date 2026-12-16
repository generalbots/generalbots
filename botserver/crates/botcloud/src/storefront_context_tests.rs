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
