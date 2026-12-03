//! Pure unit tests for the #2668 share-owner guard and the #GHSA share-path
//! validation.

use super::delete_bot::{share_owner_allowed, share_path_allowed};

#[test]
fn share_owner_allowed_no_requested_id_uses_caller() {
    assert!(share_owner_allowed("victim", None, false));
}

#[test]
fn share_owner_allowed_same_user() {
    assert!(share_owner_allowed("alice", Some("alice"), false));
}

#[test]
fn share_owner_allowed_rejects_forged_owner() {
    // The #2668 attack: attacker names a victim as owner.
    assert!(!share_owner_allowed("attacker", Some("victim"), false));
    assert!(!share_owner_allowed("alice", Some(""), false));
}

#[test]
fn share_owner_allowed_platform_admin_delegation() {
    // Platform admins may act for another user (support tooling).
    assert!(share_owner_allowed("admin", Some("victim"), true));
}

#[test]
fn share_path_allowed_accepts_plain_object_keys() {
    assert!(share_path_allowed("docs/report.pdf"));
    assert!(share_path_allowed(".hidden/file name.txt"));
    assert!(share_path_allowed("a/..b/c"));
}

#[test]
fn share_path_allowed_rejects_attribute_breakers() {
    // The GHSA-26vj-q3cj-hv5v payload: the quote ended the onclick attribute.
    assert!(!share_path_allowed("x\" onmouseover=alert(1) x=\""));
    assert!(!share_path_allowed("it's.txt"));
    assert!(!share_path_allowed("a\\..\\b"));
    assert!(!share_path_allowed("line\nbreak"));
    assert!(!share_path_allowed("nul\u{0}byte"));
    assert!(!share_path_allowed(""));
}
