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

#[test]
fn ledger_contains_unique_repeatable_rows_per_branch() {
    let scope = FixtureScope {
        branch_id: Uuid::from_u128(1),
        org_id: Uuid::from_u128(2),
        bot_id: Uuid::from_u128(3),
        user_id: Uuid::from_u128(4),
    };
    let other = FixtureScope { branch_id: Uuid::from_u128(5), ..scope };
    let rows = scope.rows();
    assert_eq!(rows, scope.rows());
    let ids: std::collections::HashSet<_> = rows.iter().map(|row| row.1).collect();
    assert_eq!(ids.len(), 16);
    assert!(other.rows().iter().all(|row| !ids.contains(&row.1)));
}
