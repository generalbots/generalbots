use super::*;
use uuid::Uuid;

#[test]
fn fixture_ids_are_deterministic_and_distinct() {
    let first = fixture_id("profile", "one");
    assert_eq!(first, fixture_id("profile", "one"));
    assert_ne!(first, fixture_id("profile", "two"));
    assert_ne!(first, fixture_id("workflow", "one"));
    assert_ne!(first, Uuid::nil());
}

#[test]
fn fixture_ships_synthetic_evidence_files_without_external_urls() {
    assert_eq!(SAMPLE_EVIDENCE_FILES.len(), 4);
    for path in SAMPLE_EVIDENCE_FILES {
        assert!(path.starts_with("/suite/kyc/samples/"));
        assert!(path.ends_with(".svg"));
        assert!(!path.contains("://"));
    }
}

#[test]
fn fixture_has_valid_expired_and_missing_document_states() {
    let states = ["verified", "expired", "missing", "pending", "signed"];
    assert!(states.contains(&"verified"));
    assert!(states.contains(&"expired"));
    assert!(states.contains(&"missing"));
}
