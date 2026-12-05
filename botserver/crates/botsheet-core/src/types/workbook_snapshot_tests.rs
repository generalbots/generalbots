//! Signed workbook snapshots (#3198): canonical rules, digest and signature.

use chrono::Utc;

use super::*;
use crate::types::enterprise_policy::{ClassificationLevel, WatermarkPolicy};
use crate::types::WorkbookSnapshot;

fn watermarked(text: &str) -> EnterprisePolicy {
    let mut policy = EnterprisePolicy::default();
    policy.watermark = WatermarkPolicy {
        required: true,
        text: text.to_string(),
    };
    policy
}

#[test]
fn the_canonical_document_is_deterministic_and_key_sorted() {
    let mut policy = watermarked("CONFIDENTIAL");
    policy.internal_domains = vec!["zeta.test".to_string(), "example.com".to_string()];
    let first = canonical_rules(&policy);
    let again = canonical_rules(&policy);
    assert_eq!(first, again, "the same rules must serialize identically");
    let sorted = first.find("example.com").unwrap_or(0);
    let later = first.find("zeta.test").unwrap_or(0);
    assert!(sorted < later, "domains are not sorted: {first}");
}

#[test]
fn a_rule_change_changes_the_digest() {
    let base = watermarked("CONFIDENTIAL");
    let other = watermarked("RESTRICTED");
    assert_ne!(
        digest(&canonical_rules(&base)),
        digest(&canonical_rules(&other))
    );
    let mut level = base.clone();
    level.classification.level = ClassificationLevel::Restricted;
    assert_ne!(
        digest(&canonical_rules(&base)),
        digest(&canonical_rules(&level))
    );
}

#[test]
fn an_unkeyed_snapshot_uses_the_canonical_digest() {
    let policy = watermarked("CONFIDENTIAL");
    let snapshot = create(&policy, "Alice", Utc::now(), None);
    assert_eq!(snapshot.algorithm, ALGORITHM_SHA256);
    assert_eq!(snapshot.signature, snapshot.hash);
    assert!(verify(&policy, &snapshot, None));
    assert!(!snapshot.is_keyed());
}

#[test]
fn a_keyed_snapshot_uses_hmac_and_refuses_a_wrong_secret() {
    let policy = watermarked("CONFIDENTIAL");
    let secret = "unit-test-secret-value";
    let snapshot = create(&policy, "Alice", Utc::now(), Some(secret));
    assert_eq!(snapshot.algorithm, ALGORITHM_HMAC_SHA256);
    assert_ne!(snapshot.signature, snapshot.hash);
    assert!(verify(&policy, &snapshot, Some(secret)));
    assert!(!verify(&policy, &snapshot, Some("another-secret-value")));
    assert!(!verify(&policy, &snapshot, None));
}

#[test]
fn tampering_with_the_rules_invalidates_the_signature() {
    let policy = watermarked("CONFIDENTIAL");
    let snapshot = create(&policy, "Alice", Utc::now(), None);
    let mut tampered = policy.clone();
    tampered.protection.locked = true;
    assert!(!verify(&tampered, &snapshot, None));
    let mut forged = snapshot.clone();
    forged.signature = "00".repeat(32);
    assert!(!verify(&policy, &forged, None));
}

#[test]
fn the_hmac_matches_the_rfc_4231_vector() {
    // RFC 4231 test case 2: key "Jefe", data "what do ya want for nothing?".
    let expected = "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843";
    assert_eq!(
        hmac_digest("Jefe", "what do ya want for nothing?").as_deref(),
        Some(expected)
    );
}

#[test]
fn the_record_round_trips_through_json() {
    let policy = watermarked("CONFIDENTIAL");
    let snapshot = create(&policy, "Alice", Utc::now(), None);
    let encoded = serde_json::to_string(&snapshot).expect("snapshot serializes");
    let decoded: WorkbookSnapshot = serde_json::from_str(&encoded).expect("snapshot deserializes");
    assert_eq!(decoded, snapshot);
    assert!(encoded.contains("\"createdBy\":\"Alice\""));
}

#[test]
fn the_constant_time_comparison_is_exact() {
    assert!(constant_time_eq(b"abc", b"abc"));
    assert!(!constant_time_eq(b"abc", b"abd"));
    assert!(!constant_time_eq(b"abc", b"ab"));
}
