//! #2811 / #4230 — signup verification trust and resumable contract tests.

use super::signup_email_verified;

#[test]
fn forged_or_missing_verified_flag_never_verifies() {
    assert!(!signup_email_verified(None, "user@example.com"));
    assert!(!signup_email_verified(Some("attacker@evil.example"), "user@example.com"));
    assert!(!signup_email_verified(Some(""), "user@example.com"));
}

#[test]
fn only_the_idp_echo_for_the_same_address_verifies() {
    assert!(signup_email_verified(Some("user@example.com"), "user@example.com"));
    assert!(signup_email_verified(Some(" USER@Example.com "), "user@example.com"));
}

#[test]
fn signup_attempt_fingerprint_never_contains_or_accepts_a_password() {
    use crate::resume::{request_fingerprint, SignupSelection};
    let selection = SignupSelection {
        email: "user@example.com".to_string(),
        display_name: "User".to_string(),
        bot_name: "Bot".to_string(),
        bot_slug: "bot".to_string(),
        bot_host: "bot.generalbots.org".to_string(),
        plan: "shared".to_string(),
        template: Some("core/default.gbai".to_string()),
        provider: None,
        offer: None,
        provider_slug: None,
    };
    let fingerprint = request_fingerprint(&selection);
    assert_eq!(fingerprint.len(), 64);
    assert_ne!(fingerprint, "Sup3rS3cret!");
    assert!(!fingerprint.contains("Sup3rS3cret!"));
    let changed = SignupSelection {
        template: Some("sales/helpdesk.gbai".to_string()),
        ..selection
    };
    assert_ne!(fingerprint, request_fingerprint(&changed));
}

#[test]
fn pending_signup_status_does_not_claim_readiness() {
    use crate::resume::{
        build_public_status, SignupStatus, SignupStatusSnapshot, SetupStage, VerificationState,
    };
    use chrono::Utc;
    use serde_json::json;
    let now = Utc::now();
    let snapshot = SignupStatusSnapshot {
        status: SignupStatus::VerifiedSetupPending,
        verification_state: VerificationState::Verified,
        setup_stage: SetupStage::BotFiles,
        first_bot_id: Some(uuid::Uuid::new_v4()),
        plan: "shared".to_string(),
        request_summary: json!({"plan": "shared"}),
        support_reference: "SG-1234ABCD".to_string(),
        last_safe_error: Some("template_unavailable".to_string()),
        expires_at: now + chrono::Duration::hours(1),
        completed_at: None,
        refresh_count: 0,
        last_notification_at: None,
        resend_window_started_at: None,
        resend_count_in_window: 0,
    };
    let public = build_public_status(&snapshot, now);
    assert!(!public.ready);
    assert!(public.setup_pending);
    assert_eq!(public.first_bot_id, None);
    assert!(public.last_safe_error.is_some());
}
