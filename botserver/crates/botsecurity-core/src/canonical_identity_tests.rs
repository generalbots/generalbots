//! Offline tests for the one identity derivation (#3210 follow-up).
//!
//! The pinned value is recomputed independently, never read out of the code
//! under test: `UUIDv5(NAMESPACE_DNS, "zitadel:380726576955786242")` computed
//! with Python's `uuid.uuid5` is `7abd9115-8b4c-5fda-a77c-249563796719`, the id
//! `botsheet`, `botcoredirectory` and the directory SCIM tests already pin.

use super::{canonical_user_id, ZITADEL_SEED_PREFIX};
use uuid::Uuid;

/// A Zitadel subject and the `users.id` every transport must agree on.
const ZITADEL_SUBJECT: &str = "380726576955786242";
const ZITADEL_USER_ID: &str = "7abd9115-8b4c-5fda-a77c-249563796719";

#[test]
fn a_zitadel_subject_resolves_to_the_pinned_users_id() {
    let expected = Uuid::parse_str(ZITADEL_USER_ID);
    assert_eq!(
        canonical_user_id(ZITADEL_SUBJECT),
        expected.ok(),
        "{ZITADEL_SUBJECT} must map to the id the rest of the server stores"
    );
}

#[test]
fn a_uuid_subject_is_its_own_identity() {
    let subject = "11111111-1111-1111-1111-111111111111";
    assert_eq!(
        canonical_user_id(subject).map(|id| id.to_string()),
        Some(subject.to_string())
    );
    // Braced and simple spellings of the same UUID are the same person.
    assert_eq!(
        canonical_user_id("11111111111111111111111111111111"),
        canonical_user_id(subject)
    );
}

#[test]
fn surrounding_whitespace_does_not_fork_the_identity() {
    assert_eq!(
        canonical_user_id(&format!("  {ZITADEL_SUBJECT}\n")),
        canonical_user_id(ZITADEL_SUBJECT)
    );
}

#[test]
fn a_blank_subject_names_nobody() {
    for subject in ["", " ", "\t\n"] {
        assert_eq!(canonical_user_id(subject), None, "{subject:?}");
    }
}

#[test]
fn distinct_subjects_never_collapse_into_one_id() {
    let ids = ["u1", "u2", "ana@example.com", ZITADEL_SUBJECT]
        .into_iter()
        .filter_map(canonical_user_id)
        .collect::<Vec<_>>();
    let mut unique = ids.clone();
    unique.sort_unstable();
    unique.dedup();
    assert_eq!(unique.len(), ids.len(), "{ids:?}");
}

#[test]
fn a_non_uuid_subject_uses_the_dns_namespace_and_the_zitadel_seed() {
    // The seed is what makes the id reproducible on another host and in
    // another language; this pins it without making the constant authoritative.
    assert_eq!(ZITADEL_SEED_PREFIX, "zitadel:");
    assert_eq!(
        canonical_user_id("u1"),
        Some(Uuid::new_v5(
            &Uuid::NAMESPACE_DNS,
            format!("{ZITADEL_SEED_PREFIX}u1").as_bytes()
        ))
    );
}
