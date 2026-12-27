//! History-prefix and replace-guard tests (#3762).
//!
//! The snapshot failure/success flows live in `version_snapshot_tests.rs`.

use super::*;

/// History lives under the caller's own scope and under the file's own key,
/// so another user (or another file) can never be restored over this one.
#[test]
fn history_prefix_is_scoped_to_user_and_file() {
    assert_eq!(
        versions_prefix(&FileScope::User, "u-1", "users/u-1/docs/a.txt"),
        ".versions/users/u-1/docs/a.txt/"
    );
    assert_eq!(
        versions_prefix(&FileScope::Bot, "", "docs/a.txt"),
        ".versions/docs/a.txt/"
    );
    assert!(
        !versions_prefix(&FileScope::User, "u-1", "users/u-1/docs/a.txt")
            .contains("users/u-1/users/u-1")
    );
}

#[test]
fn restore_accepts_only_a_revision_of_this_file() {
    let prefix = versions_prefix(&FileScope::User, "u-1", "users/u-1/docs/a.txt");
    assert!(version_belongs_to_file(
        &prefix,
        &format!("{prefix}20261101T120000000Z")
    ));
    assert!(
        !version_belongs_to_file(
            &prefix,
            ".versions/users/u-1/docs/b.txt/20261101T120000000Z"
        ),
        "another file's history must be refused"
    );
    assert!(
        !version_belongs_to_file(
            &prefix,
            ".versions/users/u-2/docs/a.txt/20261101T120000000Z"
        ),
        "another user's history must be refused"
    );
    assert!(
        !version_belongs_to_file(&prefix, &prefix),
        "the directory itself is not a revision"
    );
}

#[test]
fn only_a_storage_absence_answer_counts_as_a_new_object() {
    assert!(reports_absence(
        "S3 GET failed with status 404 Not Found for acme.gbai/users/u-1/docs/a.txt: NoSuchKey"
    ));
    assert!(reports_absence(
        "S3 GET failed with status 404 Not Found: NoSuchBucket"
    ));
    assert!(reports_absence(
        "S3 GET failed: The specified key does not exist."
    ));
    assert!(reports_absence(
        "S3 GET failed with status 404 Not Found for bucket/key/"
    ));
    assert!(
        !reports_absence("S3 GET failed with status 503 Service Unavailable: busy"),
        "a 5xx is not proof of absence"
    );
    assert!(
        !reports_absence("Failed to download from S3: connection refused"),
        "a transport error is not proof of absence"
    );
}

#[test]
fn an_unavailable_snapshot_is_a_retriable_refusal_without_storage_detail() {
    let outcome = SnapshotOutcome::Unavailable(SnapshotFailure::read(
        "S3 GET failed for https://internal.example/secret".to_string(),
    ));
    let refused = require_previous_revision(outcome);
    assert!(
        refused.is_err(),
        "an unavailable snapshot must refuse the replace"
    );
    let Err((status, Json(body))) = refused else {
        return;
    };
    assert_eq!(status, StatusCode::SERVICE_UNAVAILABLE);
    let message = body["error"].as_str().unwrap_or("");
    assert!(
        message.contains("nothing was replaced"),
        "the refusal must say the replace did not happen: {message:?}"
    );
    assert!(
        !message.contains("S3") && !message.contains("internal.example"),
        "storage detail must not reach the client: {message:?}"
    );
}

#[test]
fn a_preserved_or_new_object_is_accepted_for_the_replace() {
    assert!(require_previous_revision(SnapshotOutcome::NewObject).is_ok());
    assert!(require_previous_revision(SnapshotOutcome::Preserved {
        version_key: ".versions/users/u-1/docs/a.txt/20261214T120000000Z".to_string(),
        size: 1,
    })
    .is_ok());
}
