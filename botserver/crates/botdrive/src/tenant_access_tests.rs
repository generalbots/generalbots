//! Decision-table tests for the Drive tenant boundary (#3172, #3173, #3174).
//!
//! These exercise the pure half of [`super`] — which bucket names a caller is
//! entitled to, and whether a path stays in the caller's own namespace — so
//! they need no database.

use super::*;

const DEFAULT_BUCKET: &str = "acme_default";

fn org(text: &str) -> Vec<String> {
    vec![text.to_string()]
}

#[test]
fn the_personal_bucket_is_allowed() {
    let allowed = allowed_bucket_names("6f1c2f9e-0000-4000-8000-000000000001", DEFAULT_BUCKET, &[]);
    assert!(tenant_allows(
        &allowed,
        "user-6f1c2f9e-0000-4000-8000-000000000001"
    ));
}

#[test]
fn the_instance_default_bucket_is_allowed() {
    let allowed = allowed_bucket_names("alice@example.com", DEFAULT_BUCKET, &[]);
    assert!(tenant_allows(&allowed, DEFAULT_BUCKET));
}

#[test]
fn the_callers_own_org_bucket_is_allowed() {
    let allowed = allowed_bucket_names("u-alice", DEFAULT_BUCKET, &org("beiner.gborg"));
    assert!(tenant_allows(&allowed, "beiner.gborg"));
}

#[test]
fn a_foreign_org_bucket_is_denied() {
    let allowed = allowed_bucket_names("u-alice", DEFAULT_BUCKET, &org("beiner.gborg"));
    assert!(!tenant_allows(&allowed, "other.gborg"));
}

#[test]
fn an_arbitrary_bucket_name_is_denied() {
    let allowed = allowed_bucket_names("u-alice", DEFAULT_BUCKET, &org("beiner.gborg"));
    for requested in ["secret-bucket", "*", "..", "gborg", "BEINER.GBORG"] {
        assert!(
            !tenant_allows(&allowed, requested),
            "'{requested}' must not be granted"
        );
    }
}

#[test]
fn an_empty_bucket_is_denied() {
    let allowed = allowed_bucket_names("u-alice", DEFAULT_BUCKET, &[]);
    assert!(!tenant_allows(&allowed, ""));
    assert!(!tenant_allows(&allowed, "   "));
}

#[test]
fn the_allow_list_has_no_duplicates_and_skips_blanks() {
    let allowed = allowed_bucket_names(
        "u-alice",
        DEFAULT_BUCKET,
        &[
            "beiner.gborg".to_string(),
            "beiner.gborg".to_string(),
            " ".to_string(),
        ],
    );
    assert_eq!(allowed.len(), 3, "personal, default and one org bucket");
    assert_eq!(
        allowed
            .iter()
            .filter(|bucket| *bucket == "beiner.gborg")
            .count(),
        1
    );
}

#[test]
fn the_personal_bucket_is_derived_from_the_sanitised_id() {
    let allowed = allowed_bucket_names("Alice@Example.com", DEFAULT_BUCKET, &[]);
    assert!(tenant_allows(&allowed, "user-alice-example.com"));
}

#[test]
fn a_path_in_the_callers_namespace_is_allowed() {
    assert!(path_belongs_to_owner(
        "users/6f1c2f9e-0000-4000-8000-000000000001/docs/report.docx",
        "6f1c2f9e-0000-4000-8000-000000000001"
    ));
    assert!(path_belongs_to_owner(
        "/users/Alice/docs/report.docx",
        "alice"
    ));
}

#[test]
fn a_path_in_another_members_namespace_is_denied() {
    assert!(!path_belongs_to_owner(
        "users/bob/docs/report.docx",
        "alice"
    ));
    assert!(!path_belongs_to_owner("users//etc/passwd", "alice"));
}

#[test]
fn an_org_workspace_path_is_not_narrowed() {
    assert!(path_belongs_to_owner(
        "main.gbai/acme.gbdrive/budget.xlsx",
        "alice"
    ));
}

#[test]
fn an_empty_path_is_not_owner_scoped() {
    assert!(path_belongs_to_owner("", "alice"));
    assert!(!path_belongs_to_owner("users/alice/docs/a.md", ""));
}
