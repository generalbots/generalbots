//! Deterministic offline behavioral tests for Plaid read-only feeds (#4391).

mod sync;

use std::fs;
use std::path::PathBuf;

use base64::Engine as _;
use botbanking::plaid::{
    evaluate_institution, normalize_account, NormalizedAccount, READ_ONLY_SCOPES,
};
use serde_json::Value;
use sha2::{Digest, Sha256};

use crate::providers::plaid::{
    evaluate_plaid_selection, parse_plaid_notification, plaid_notification_action,
    verification_public_key_bytes, verify_plaid_verification,
};

fn fixture(name: &str) -> Value {
    let path = PathBuf::from(env!("CARGO_MANIFEST_DIR"))
        .join("../../..")
        .join("scripts/botcheck/tests/fixtures/plaid_fixtures")
        .join(name);
    let raw = fs::read_to_string(&path).expect("read fixture");
    serde_json::from_str(&raw).expect("parse fixture")
}

fn normalized_accounts() -> Vec<NormalizedAccount> {
    fixture("accounts.json")
        .as_array()
        .expect("accounts array")
        .iter()
        .filter_map(|raw| {
            let country = raw.get("country").and_then(Value::as_str).unwrap_or("US");
            normalize_account(raw, country, true).ok()
        })
        .collect()
}

fn page_for_cursor(pages: &[Value], cursor: Option<&str>) -> Value {
    match cursor {
        None => pages[0].clone(),
        Some("cursor-2") => pages[1].clone(),
        Some(other) => panic!("unexpected cursor {other}"),
    }
}

#[test]
fn us_and_canadian_examples_keep_identity_separate_and_report_exact_limits() {
    let us = fixture("us_institution.json");
    let ca = fixture("ca_institution.json");
    let us_eval = evaluate_institution(&us, "US", true);
    let ca_eval = evaluate_institution(&ca, "CA", true);
    assert!(us_eval.eligible);
    assert_eq!(us_eval.country, "US");
    assert_eq!(us_eval.currency, "USD");
    assert!(ca_eval.eligible);
    assert_eq!(ca_eval.country, "CA");
    assert_eq!(ca_eval.currency, "CAD");

    let accounts = normalized_accounts();
    let us_account = accounts
        .iter()
        .find(|account| account.provider_account_id == "acc_us_checking_1")
        .expect("US account");
    let ca_account = accounts
        .iter()
        .find(|account| account.provider_account_id == "acc_ca_checking_1")
        .expect("CA account");
    assert_eq!(us_account.currency, "USD");
    assert_eq!(ca_account.currency, "CAD");
    assert_ne!(us_account.identity_key(), ca_account.identity_key());
    assert!(us_account.identity_key().contains(":US:USD:acc_us_checking_1"));
    assert!(ca_account.identity_key().contains(":CA:CAD:acc_ca_checking_1"));
    assert!(accounts
        .iter()
        .all(|account| account.provider_account_id != "acc_us_credit_1"));

    let accounts_json = fixture("accounts.json");
    let raw_us = accounts_json.as_array().expect("accounts")[0].clone();
    let report = evaluate_plaid_selection(&crate::providers::plaid::PlaidSelectionRequest {
        country: "US".to_string(),
        institution: fixture("unsupported_business_institution.json"),
        accounts: vec![raw_us],
        granted_accounts: vec!["acc_us_checking_1".to_string()],
        scopes: READ_ONLY_SCOPES.iter().map(|value| value.to_string()).collect(),
        provider_enabled: true,
        business_requested: true,
    });
    assert!(!report.ready);
    let error = report.ensure_ready().err().expect("unsupported business");
    assert_eq!(error.code(), "unsupported_business_account");
    assert!(error.to_string().contains("does not support business accounts"));
    assert_eq!(report.institution.reason_code, Some("unsupported_business_account"));

    let missing_product = evaluate_institution(
        &fixture("missing_transactions_institution.json"),
        "CA",
        true,
    );
    assert!(!missing_product.eligible);
    assert_eq!(missing_product.reason_code, Some("missing_transactions_product"));
    assert!(missing_product
        .limitation
        .as_deref()
        .unwrap_or("")
        .contains("does not list the Transactions product"));
}

fn b64(input: &[u8]) -> String {
    base64::engine::general_purpose::URL_SAFE_NO_PAD.encode(input)
}

fn sha256_hex(body: &[u8]) -> String {
    let digest = Sha256::digest(body);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

#[test]
fn notifications_are_deduplicated_coalesced_and_verification_checks_digest_and_freshness() {
    let sync = fixture("webhook_sync_updates.json");
    let notification = parse_plaid_notification(&sync, 1_000).expect("sync notification");
    assert_eq!(
        plaid_notification_action(&notification),
        crate::providers::plaid::PlaidNotificationAction::SyncRequested
    );
    let mut queue = crate::providers::plaid::PlaidRefreshQueue::new();
    assert_eq!(
        queue.enqueue(&notification, Some("connection-1"), 30),
        crate::providers::plaid::PlaidRefreshDecision::Accepted
    );
    assert_eq!(
        queue.enqueue(&notification, Some("connection-1"), 30),
        crate::providers::plaid::PlaidRefreshDecision::Duplicate
    );
    let mut burst = notification.clone();
    burst.webhook_id = Some("wh-us-2".to_string());
    burst.received_at = 1_010;
    assert_eq!(
        queue.enqueue(&burst, Some("connection-1"), 30),
        crate::providers::plaid::PlaidRefreshDecision::Coalesced
    );
    let pending = queue.pending_for("item-us-1").expect("pending refresh");
    assert_eq!(pending.coalesced_count, 2);
    assert_eq!(pending.item_id, "item-us-1");
    assert_eq!(queue.pending_count(), 1);

    let item_error = parse_plaid_notification(&fixture("webhook_item_error.json"), 1_000)
        .expect("item error");
    assert_eq!(
        plaid_notification_action(&item_error),
        crate::providers::plaid::PlaidNotificationAction::ReauthorizationRequired
    );
    let product = parse_plaid_notification(&fixture("webhook_product_unavailable.json"), 1_000)
        .expect("product error");
    assert_eq!(
        plaid_notification_action(&product),
        crate::providers::plaid::PlaidNotificationAction::ProductUnavailable
    );

    let body = br#"{"webhook_type":"TRANSACTIONS","webhook_code":"SYNC_UPDATES_AVAILABLE","item_id":"item-us-1"}"#;
    let now = 1_000_i64;
    let header_part = b64(br#"{"alg":"ES256","kid":"kid-test-1"}"#);
    let payload_part = b64(
        format!(
            r#"{{"iat":{},"request_body_sha256":"{}"}}"#,
            now,
            sha256_hex(body)
        )
        .as_bytes(),
    );
    let token = format!("{header_part}.{payload_part}.{}", b64(&[7u8; 64]));
    let expected_signing_input = format!("{header_part}.{payload_part}");
    let claims = verify_plaid_verification(
        Some(&token),
        body,
        now,
        300,
        |claims, input, signature| {
            claims.key_id == "kid-test-1"
                && input == expected_signing_input.as_str()
                && signature.len() == 64
        },
    )
    .expect("valid verification token");
    assert_eq!(claims.key_id, "kid-test-1");
    assert!(verify_plaid_verification(
        Some(&token),
        br#"{"tampered":true}"#,
        now,
        300,
        |_, _, _| true,
    )
    .is_err());
    assert_eq!(
        verify_plaid_verification(Some(&token), body, now + 400, 300, |_, _, _| true)
            .err()
            .map(|error| error.code()),
        Some("webhook_verification_stale")
    );

    let x = b64(&[1u8; 32]);
    let y = b64(&[2u8; 32]);
    let jwk = serde_json::json!({ "key": { "kty": "EC", "crv": "P-256", "x": x, "y": y } });
    let public_key = verification_public_key_bytes(&jwk).expect("public key bytes");
    assert_eq!(public_key.len(), 65);
    assert_eq!(public_key[0], 0x04);
}
