//! Regression tests for #3207: a recipient of a `drive_shares` row must read
//! the owner's object from the owner's bucket, the owner keeps its own scope,
//! and a stranger (no row) is refused.

use super::cached_quota::{resolve_scope_prefix, scoped_key};
use super::read_scope::{
    classify_owner, owner_key, owner_read_target, OwnerScope, ReadGrant, ReadTarget,
};
use super::user_scope;
use crate::drive_types::FileScope;

const OWNER: &str = "6b8fb250-0000-0000-0000-000000000001";
const RECIPIENT: &str = "e482c6ff-0000-0000-0000-000000000002";
const STRANGER: &str = "11111111-0000-0000-0000-000000000003";

fn owner_bucket() -> String {
    user_scope::get_user_bucket(OWNER)
}

fn recipient_bucket() -> String {
    user_scope::get_user_bucket(RECIPIENT)
}

fn owner_path() -> String {
    format!("users/{OWNER}/uat2996_rodriguez_share.txt")
}

fn file_grant() -> ReadGrant {
    ReadGrant {
        bucket: owner_bucket(),
        path: owner_path(),
    }
}

#[test]
fn owner_reads_own_file_without_a_double_prefix() {
    let path = owner_path();
    assert_eq!(
        classify_owner(Some(owner_bucket().as_str()), &path, OWNER),
        OwnerScope::Caller
    );
    let prefix = resolve_scope_prefix(&FileScope::User, OWNER);
    let key = scoped_key(&prefix, &path);
    assert_eq!(key, path, "the owner key must not gain a second prefix");
    assert!(!key.contains(&format!("{OWNER}/users/{OWNER}")));
}

#[test]
fn owner_relative_path_resolves_under_the_owner_prefix() {
    let prefix = resolve_scope_prefix(&FileScope::User, OWNER);
    assert_eq!(
        scoped_key(&prefix, "docs/report.pdf"),
        format!("users/{OWNER}/docs/report.pdf")
    );
}

#[test]
fn recipient_reads_the_shared_owner_key() {
    let path = owner_path();
    assert_eq!(
        classify_owner(Some(owner_bucket().as_str()), &path, RECIPIENT),
        OwnerScope::Other(OWNER.to_string())
    );
    let expected = Some(ReadTarget {
        bucket: owner_bucket(),
        key: path.clone(),
    });
    assert_eq!(
        owner_read_target(
            OWNER,
            Some(owner_bucket().as_str()),
            &recipient_bucket(),
            &path,
            &[file_grant()]
        ),
        expected
    );
}

#[test]
fn recipient_may_send_the_owner_relative_path() {
    assert_eq!(
        owner_read_target(
            OWNER,
            Some(owner_bucket().as_str()),
            &recipient_bucket(),
            "uat2996_rodriguez_share.txt",
            &[file_grant()],
        ),
        Some(ReadTarget {
            bucket: owner_bucket(),
            key: owner_path(),
        })
    );
}

#[test]
fn recipient_reads_a_file_shared_as_a_folder() {
    let grant = ReadGrant {
        bucket: owner_bucket(),
        path: format!("users/{OWNER}/reports"),
    };
    let path = format!("users/{OWNER}/reports/2026/q1.pdf");
    assert_eq!(
        owner_read_target(
            OWNER,
            Some(owner_bucket().as_str()),
            &recipient_bucket(),
            &path,
            &[grant]
        ),
        Some(ReadTarget {
            bucket: owner_bucket(),
            key: path.clone(),
        })
    );
}

#[test]
fn write_grants_are_loaded_and_still_allow_reading() {
    // `load_read_grants` does not filter on `permissions`: a `write` row also
    // grants reading. The pure resolver only needs the bucket and path.
    let grant = ReadGrant {
        bucket: owner_bucket(),
        path: owner_path(),
    };
    let target = owner_read_target(
        OWNER,
        Some(owner_bucket().as_str()),
        &recipient_bucket(),
        &owner_path(),
        &[grant],
    );
    assert!(target.is_some());
}

#[test]
fn stranger_without_a_grant_is_refused() {
    assert_eq!(
        owner_read_target(
            OWNER,
            Some(owner_bucket().as_str()),
            &user_scope::get_user_bucket(STRANGER),
            &owner_path(),
            &[],
        ),
        None
    );
}

#[test]
fn grant_for_another_path_does_not_cover_the_requested_one() {
    let other = ReadGrant {
        bucket: owner_bucket(),
        path: format!("users/{OWNER}/public/readme.txt"),
    };
    assert_eq!(
        owner_read_target(
            OWNER,
            Some(owner_bucket().as_str()),
            &recipient_bucket(),
            &owner_path(),
            &[other],
        ),
        None
    );
}

#[test]
fn grant_for_another_bucket_does_not_cover_the_requested_one() {
    let grant = ReadGrant {
        bucket: "user-somebody-else".to_string(),
        path: owner_path(),
    };
    assert_eq!(
        owner_read_target(
            OWNER,
            Some(owner_bucket().as_str()),
            &recipient_bucket(),
            &owner_path(),
            &[grant],
        ),
        None
    );
}

#[test]
fn traversal_cannot_leave_the_owner_prefix() {
    // `normalize_path` drops `..` before the key is built.
    assert_eq!(
        owner_key(OWNER, &format!("users/{OWNER}/../../{STRANGER}/secret.txt")),
        format!("users/{OWNER}/{STRANGER}/secret.txt")
    );
    // A path naming another user's tree with the owner's grant is not covered.
    assert_eq!(
        owner_read_target(
            STRANGER,
            Some(user_scope::get_user_bucket(STRANGER).as_str()),
            &recipient_bucket(),
            &format!("users/{STRANGER}/secret.txt"),
            &[file_grant()],
        ),
        None
    );
}

#[test]
fn two_identities_in_one_request_are_ambiguous() {
    assert_eq!(
        classify_owner(
            Some(user_scope::get_user_bucket(OWNER).as_str()),
            &format!("users/{RECIPIENT}/notes.txt"),
            STRANGER,
        ),
        OwnerScope::Ambiguous
    );
}

#[test]
fn a_legacy_caller_bucket_with_a_shared_path_is_recognised() {
    let path = owner_path();
    assert_eq!(
        classify_owner(Some(recipient_bucket().as_str()), &path, RECIPIENT),
        OwnerScope::Other(OWNER.to_string())
    );
    // The stale caller bucket is a hint only: the grant's bucket wins.
    assert_eq!(
        owner_read_target(
            OWNER,
            Some(recipient_bucket().as_str()),
            &recipient_bucket(),
            &path,
            &[file_grant()]
        ),
        Some(ReadTarget {
            bucket: owner_bucket(),
            key: path.clone(),
        })
    );
}

#[test]
fn own_bucket_and_own_path_stay_in_the_caller_scope() {
    let prefix = resolve_scope_prefix(&FileScope::User, RECIPIENT);
    assert_eq!(
        classify_owner(
            Some(recipient_bucket().as_str()),
            &format!("users/{RECIPIENT}/a.txt"),
            RECIPIENT
        ),
        OwnerScope::Caller
    );
    assert_eq!(
        scoped_key(&prefix, &format!("users/{RECIPIENT}/a.txt")),
        format!("users/{RECIPIENT}/a.txt")
    );
}
