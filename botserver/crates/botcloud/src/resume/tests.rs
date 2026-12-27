//! Pure regression tests for resumable signup state/token/address rules (#4230).

use super::*;
use chrono::Utc;
use serde_json::json;
use uuid::Uuid;

fn selection() -> SignupSelection {
    SignupSelection {
        email: "user@example.com".to_string(),
        display_name: "User Example".to_string(),
        bot_name: "My Bot".to_string(),
        bot_slug: "my-bot".to_string(),
        bot_host: "my-bot.generalbots.org".to_string(),
        plan: "free".to_string(),
        template: Some("core/default.gbai".to_string()),
        provider: Some("default".to_string()),
        offer: Some("starter".to_string()),
        provider_slug: Some("default".to_string()),
    }
}

fn snapshot(status: SignupStatus) -> SignupStatusSnapshot {
    let now = Utc::now();
    SignupStatusSnapshot {
        status,
        verification_state: VerificationState::Unverified,
        setup_stage: SetupStage::Directory,
        first_bot_id: Some(Uuid::new_v4()),
        plan: "free".to_string(),
        request_summary: json!({"plan": "free"}),
        support_reference: "SG-ABCDEF12".to_string(),
        last_safe_error: None,
        expires_at: now + chrono::Duration::hours(1),
        completed_at: None,
        refresh_count: 0,
        last_notification_at: None,
        resend_window_started_at: None,
        resend_count_in_window: 0,
    }
}

#[test]
fn request_fingerprint_is_stable_and_reviews_any_selection_change() {
    let base = selection();
    let fp = request_fingerprint(&base);
    assert_eq!(fp.len(), 64);
    assert_eq!(fp, request_fingerprint(&base));
    assert_ne!(fp, request_fingerprint(&SignupSelection { plan: "shared".into(), ..base.clone() }));
    assert_ne!(fp, request_fingerprint(&SignupSelection { template: None, ..base.clone() }));
    assert_ne!(fp, request_fingerprint(&SignupSelection { offer: Some("other".into()), ..base.clone() }));
    assert_ne!(fp, request_fingerprint(&SignupSelection { provider: Some("other".into()), ..base.clone() }));
    assert_ne!(fp, request_fingerprint(&SignupSelection { bot_host: "other.generalbots.org".into(), ..base }));
}

#[test]
fn idempotency_key_is_stable_and_ignores_untrusted_shapes() {
    let fp = "a".repeat(64);
    assert_eq!(derive_idempotency_key(None, &fp), format!("fingerprint:{fp}"));
    assert_eq!(derive_idempotency_key(Some("  client-key-1  "), &fp), "client-key-1");
    assert_eq!(derive_idempotency_key(Some("bad key\n"), &fp), format!("fingerprint:{fp}"));
}

#[test]
fn dns_address_rules_reject_reserved_and_invalid_hosts() {
    assert_eq!(normalize_address_label("My Bot").expect("label"), "my-bot");
    assert_eq!(normalize_address_label("acme_inc.v2").expect("label"), "acme-incv2");
    assert_eq!(normalize_address_label("chat"), Err(SignupAddressError::ReservedLabel));
    assert_eq!(normalize_address_label("api"), Err(SignupAddressError::ReservedLabel));
    assert_eq!(normalize_address_label("###"), Err(SignupAddressError::Empty));
    assert_eq!(normalize_address_label("___"), Err(SignupAddressError::InvalidLabel));
    assert_eq!(
        bot_host("my-bot", "generalbots.org").expect("host"),
        "my-bot.generalbots.org"
    );
    assert_eq!(bot_host("my-bot", "single"), Err(SignupAddressError::InvalidHost));
    assert_eq!(bot_host("my-bot", "https://bad"), Err(SignupAddressError::InvalidHost));
}

#[test]
fn normalized_template_rejects_traversal_and_control_characters() {
    assert_eq!(normalize_template(Some(" core/default.gbai ")).unwrap(), Some("core/default.gbai".to_string()));
    assert_eq!(normalize_template(Some("   ")).unwrap(), None);
    assert!(normalize_template(Some("../secret")).is_err());
    assert!(normalize_template(Some("/etc/passwd")).is_err());
    assert!(normalize_template(Some("a\\b")).is_err());
    assert!(normalize_template(Some("a\0b")).is_err());
}

#[test]
fn resume_tokens_are_opaque_hashed_and_bound_to_cookie_parsing() {
    let token = new_resume_token();
    let other = new_resume_token();
    assert_ne!(token, other);
    assert!(!token.is_empty());
    let hash = hash_resume_token(&token);
    assert_eq!(hash.len(), 64);
    assert_ne!(hash, token);
    assert_eq!(
        cookie_value("a=1; gb-signup-resume=token.value; b=2", SIGNUP_RESUME_COOKIE).as_deref(),
        Some("token.value")
    );
    assert_eq!(cookie_value("a=1; gb-signup-resume=; b=2", SIGNUP_RESUME_COOKIE), None);
    assert_eq!(cookie_value("gb-access-token=secret", SIGNUP_RESUME_COOKIE), None);
}

#[test]
fn support_reference_carries_no_private_details() {
    for _ in 0..8 {
        let reference = new_support_reference();
        assert!(reference.starts_with("SG-"));
        assert_eq!(reference.len(), 11);
        assert!(reference[3..].chars().all(|c| c.is_ascii_hexdigit()));
    }
}

#[test]
fn awaiting_verification_is_not_ready_and_hides_first_bot_id() {
    let public = build_public_status(&snapshot(SignupStatus::AwaitingVerification), Utc::now());
    assert!(public.verification_required);
    assert!(!public.setup_pending);
    assert!(!public.ready);
    assert_eq!(public.first_bot_id, None);
    assert_eq!(public.next_action, "verify_email");
    assert!(public.can_resend);
    assert!(public.can_start_over);
}

#[test]
fn ready_exposes_server_owned_first_bot_id() {
    let mut snap = snapshot(SignupStatus::Ready);
    snap.verification_state = VerificationState::Verified;
    snap.completed_at = Some(Utc::now());
    let expected = snap.first_bot_id;
    let public = build_public_status(&snap, Utc::now());
    assert!(public.ready);
    assert_eq!(public.first_bot_id, expected);
    assert_eq!(public.next_action, "open_home");
    assert!(public.terminal);
    assert!(public.refresh_after_seconds.is_none());
}

#[test]
fn quote_only_request_resumes_its_request_summary() {
    let mut snap = snapshot(SignupStatus::QuoteRequested);
    snap.plan = "private-cloud".to_string();
    snap.request_summary = json!({"plan": "private-cloud", "quote_only": true, "bot_name": "acme"});
    snap.completed_at = Some(Utc::now());
    let public = build_public_status(&snap, Utc::now());
    assert!(public.quote_only);
    assert_eq!(public.private_cloud_request, Some(snap.request_summary.clone()));
    assert_eq!(public.next_action, "view_quote_request");
    assert!(!public.ready);
}

#[test]
fn expiry_turns_pending_attempts_terminal_but_keeps_completed_states() {
    let now = Utc::now();
    let expired = now - chrono::Duration::seconds(1);
    assert_eq!(
        effective_status(SignupStatus::AwaitingVerification, None, expired, now),
        SignupStatus::Expired
    );
    assert_eq!(
        effective_status(SignupStatus::Ready, Some(now), expired, now),
        SignupStatus::Ready
    );
    assert_eq!(
        effective_status(SignupStatus::Cancelled, Some(now), expired, now),
        SignupStatus::Cancelled
    );
}

#[test]
fn resend_cooldown_and_window_are_bounded() {
    let now = Utc::now();
    assert_eq!(
        resend_decision(now, Some(now - chrono::Duration::seconds(10)), None, 0),
        ResendDecision::Cooldown { retry_after_seconds: 50 }
    );
    assert_eq!(
        resend_decision(
            now,
            Some(now - chrono::Duration::seconds(120)),
            Some(now - chrono::Duration::seconds(60)),
            RESEND_MAX_PER_WINDOW,
        ),
        ResendDecision::WindowExhausted { retry_after_seconds: 3540 }
    );
    assert_eq!(
        resend_decision(now, Some(now - chrono::Duration::seconds(120)), Some(now - chrono::Duration::seconds(60)), 1),
        ResendDecision::Allowed
    );
}

#[test]
fn poll_budget_stops_automatic_refresh_and_keeps_manual_retry() {
    let active = poll_budget(0);
    assert!(active.allowed);
    assert_eq!(active.remaining, MAX_STATUS_POLLS);
    let capped = poll_budget(MAX_STATUS_POLLS);
    assert!(!capped.allowed);
    assert!(capped.paused);
    assert_eq!(capped.remaining, 0);
}

#[test]
fn simultaneous_address_reservations_conflict_and_expired_ones_are_reusable() {
    let now = Utc::now();
    let first = Uuid::new_v4();
    let second = Uuid::new_v4();
    assert_eq!(
        reservation_action(None, None, None, None, first, now),
        ReservationAction::Acquire
    );
    assert_eq!(
        reservation_action(Some(first), Some(SignupStatus::AwaitingVerification), Some(now + chrono::Duration::hours(1)), Some(now + chrono::Duration::hours(1)), first, now),
        ReservationAction::Reuse
    );
    assert_eq!(
        reservation_action(Some(first), Some(SignupStatus::AwaitingVerification), Some(now + chrono::Duration::hours(1)), Some(now + chrono::Duration::hours(1)), second, now),
        ReservationAction::Conflict
    );
    assert_eq!(
        reservation_action(Some(first), Some(SignupStatus::Cancelled), Some(now + chrono::Duration::hours(1)), Some(now + chrono::Duration::hours(1)), second, now),
        ReservationAction::Acquire
    );
    assert_eq!(
        reservation_action(Some(first), Some(SignupStatus::AwaitingVerification), Some(now + chrono::Duration::hours(1)), Some(now - chrono::Duration::seconds(1)), second, now),
        ReservationAction::Acquire
    );
}

#[test]
fn bot_host_validates_the_label_before_concatenating() {
    assert_eq!(bot_host("bad_label", "generalbots.org"), Err(SignupAddressError::InvalidLabel));
    assert_eq!(bot_host("bad/label", "generalbots.org"), Err(SignupAddressError::InvalidLabel));
    assert_eq!(bot_host("-bad", "generalbots.org"), Err(SignupAddressError::InvalidLabel));
    assert_eq!(bot_host("BAD", "generalbots.org"), Err(SignupAddressError::InvalidLabel));
    assert_eq!(bot_host("", "generalbots.org"), Err(SignupAddressError::InvalidLabel));
    assert_eq!(
        bot_host(&"a".repeat(64), "generalbots.org"),
        Err(SignupAddressError::InvalidLabel)
    );
    assert_eq!(
        bot_host("my-bot", "generalbots.org.").expect("normalized host"),
        "my-bot.generalbots.org"
    );
}

#[test]
fn directory_user_ids_cannot_inject_url_paths() {
    assert!(directory_user_id_is_safe("1234567890"));
    assert!(directory_user_id_is_safe("zitadel-abc123"));
    assert!(directory_user_id_is_safe("8f14e45f-ea2c-4f70-9f0e-123456789abc"));
    assert!(!directory_user_id_is_safe(""));
    assert!(!directory_user_id_is_safe("."));
    assert!(!directory_user_id_is_safe(".."));
    assert!(!directory_user_id_is_safe("../users"));
    assert!(!directory_user_id_is_safe("user/password"));
    assert!(!directory_user_id_is_safe("user?x=1"));
    assert!(!directory_user_id_is_safe("user#frag"));
    assert!(!directory_user_id_is_safe("user%2fadmin"));
    assert!(!directory_user_id_is_safe("user\n"));
    assert!(!directory_user_id_is_safe(&"a".repeat(201)));
}

#[test]
fn start_over_is_limited_to_recoverable_states() {
    assert!(can_start_over_status(SignupStatus::AwaitingVerification));
    assert!(can_start_over_status(SignupStatus::Failed));
    assert!(can_start_over_status(SignupStatus::NeedsTemplateChoice));
    assert!(can_start_over_status(SignupStatus::Expired));
    assert!(!can_start_over_status(SignupStatus::VerifiedSetupPending));
    assert!(!can_start_over_status(SignupStatus::Provisioning));
    assert!(!can_start_over_status(SignupStatus::Ready));
    assert!(!can_start_over_status(SignupStatus::QuoteRequested));
    assert!(!can_start_over_status(SignupStatus::Cancelled));
    let mut snap = snapshot(SignupStatus::Provisioning);
    snap.verification_state = VerificationState::Verified;
    let public = build_public_status(&snap, Utc::now());
    assert!(!public.can_start_over);
}

#[test]
fn a_future_resend_window_never_reports_more_than_one_hour() {
    let now = Utc::now();
    let future = now + chrono::Duration::hours(2);
    assert_eq!(
        resend_decision(now, None, Some(future), RESEND_MAX_PER_WINDOW),
        ResendDecision::WindowExhausted {
            retry_after_seconds: chrono::Duration::seconds(RESEND_WINDOW_SECONDS).num_seconds()
        }
    );
}

#[test]
fn migration_allows_new_attempts_after_cancel_or_expiry() {
    let sql = include_str!("../../../../migrations/6.9.71-signup-resume/up.sql");
    assert!(sql.contains("directory_identity_owned BOOLEAN NOT NULL DEFAULT FALSE"));
    assert!(!sql.contains("idempotency_key TEXT NOT NULL UNIQUE"));
    assert!(sql.contains("WHERE status NOT IN ('cancelled', 'expired')"));
    assert!(sql.contains("idx_signup_attempts_active_idempotency"));
}

#[test]
fn stored_queries_and_claims_ignore_inactive_attempts() {
    let store = include_str!("store.rs");
    assert!(store.contains("WHERE idempotency_key = $1 AND status NOT IN ('cancelled', 'expired')"));
    assert!(store.contains("WHERE LOWER(email) = LOWER($1) AND status NOT IN ('cancelled', 'expired')"));
    assert!(store.contains("expires_at > $2"));
    assert!(store.contains("verification_state <> 'verified'"));
    assert!(store.contains("resend_count_in_window < 5"));
    let api = include_str!("../api/signup_resume.rs");
    assert!(api.contains("claim_resend_slot"));
    assert!(api.contains("directory_identity_owned"));
    assert!(api.contains("parsed_verification() != VerificationState::Verified"));
}

#[test]
fn unverified_failures_are_not_offered_manual_setup_retry() {
    let failed = snapshot(SignupStatus::Failed);
    let public = build_public_status(&failed, Utc::now());
    assert!(!public.can_retry);
    assert!(public.can_start_over);
    let mut verified = snapshot(SignupStatus::Failed);
    verified.verification_state = VerificationState::Verified;
    let public = build_public_status(&verified, Utc::now());
    assert!(public.can_retry);
}

#[test]
fn new_tokens_are_url_safe_and_fit_the_cookie_value() {
    let token = new_resume_token();
    assert_eq!(token.len(), 43);
    assert!(token
        .chars()
        .all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_'));
    assert_eq!(hash_resume_token(&token).len(), 64);
}

#[test]
fn disposable_email_domains_and_attempt_limits_are_enforced() {
    assert_eq!(email_domain("User@Example.COM ").as_deref(), Some("example.com"));
    assert_eq!(email_domain("invalid"), None);
    assert!(is_disposable_email("person@mailinator.com"));
    assert!(is_disposable_email("person@sub.mailinator.com"));
    assert!(!is_disposable_email("person@example.com"));
    assert_eq!(SIGNUP_IDENTITY_ATTEMPTS_PER_DAY, 3);
    assert_eq!(SIGNUP_DOMAIN_ATTEMPTS_PER_DAY, 10);
    assert_eq!(
        SignupStatus::parse("awaiting_verification"),
        Some(SignupStatus::AwaitingVerification)
    );
}

#[test]
fn capacity_fixture_counts_fallback_free_organizations_and_trials() {
    let fixture = include_str!("../../fixtures/signup_quota_4653.json");
    let rows: Vec<CapacityPlanRow> =
        serde_json::from_str(fixture).expect("valid signup quota fixture");
    let counts = summarize_capacity_plan_rows(&rows);
    assert_eq!(counts.free_accounts, 27, "14 active Free + 13 fallback Free");
    assert_eq!(counts.shared_accounts, 2, "two Standard trial organizations");
    let duplicate = CapacityPlanRow {
        org_id: rows[0].org_id,
        plan_key: Some("free".to_string()),
        status: Some("active".to_string()),
    };
    let mut with_duplicate = rows.clone();
    with_duplicate.push(duplicate);
    assert_eq!(summarize_capacity_plan_rows(&with_duplicate), counts);
}

#[test]
fn signup_capacity_and_cleanup_sources_keep_the_hardening_wired() {
    let allocation = include_str!("allocation.rs");
    assert!(allocation.contains("FROM organizations o"));
    assert!(allocation.contains("NOT EXISTS"));
    assert!(allocation.contains("COALESCE(br.plan_key"));
    let cleanup = include_str!("cleanup.rs");
    assert!(cleanup.contains("directory_identity_owned = false"));
    assert!(cleanup.contains("directory_cleanup_candidates"));
    assert!(cleanup.contains("sweep_unverified_signup_cleanup"));
    let directory = include_str!("directory.rs");
    assert!(directory.contains("StatusCode::NOT_FOUND"));
    let api = include_str!("../api/signup_resume.rs");
    assert!(api.contains("spawn_directory_cleanup_if_due"));
    assert!(api.contains("cleanup_directory_identity_for_attempt"));
    let signup = include_str!("../api/signup.rs");
    assert!(signup.contains("chosen_plan == \"shared\""));
    assert!(signup.contains("trial_requires_checkout"));
}

#[test]
fn unverified_directory_cleanup_requires_expired_or_cancelled_owned_identity() {
    let now = Utc::now();
    let future = now + chrono::Duration::hours(1);
    let past = now - chrono::Duration::seconds(1);
    assert!(unverified_directory_cleanup_due(
        VerificationState::Unverified,
        true,
        Some("dir-owned"),
        SignupStatus::AwaitingVerification,
        None,
        past,
        now
    ));
    assert!(unverified_directory_cleanup_due(
        VerificationState::Unknown,
        true,
        Some("dir-owned"),
        SignupStatus::Cancelled,
        Some(now),
        future,
        now
    ));
    assert!(!unverified_directory_cleanup_due(
        VerificationState::Unverified,
        true,
        Some("dir-owned"),
        SignupStatus::AwaitingVerification,
        None,
        future,
        now
    ));
    assert!(!unverified_directory_cleanup_due(
        VerificationState::Verified,
        true,
        Some("dir-owned"),
        SignupStatus::Expired,
        None,
        past,
        now
    ));
}
