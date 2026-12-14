//! #3476 — the revision contract must return the exact bytes a decision
//! binds to, scoped to the caller's tenant, and must keep that revision after
//! an external change invalidates the route.

use super::*;

#[test]
fn revision_returns_exact_bound_content_and_route() {
    let (store, id) = store_with_contract();
    let view = store
        .revision(TENANT_A, id, "alice")
        .expect("revision view");
    assert_eq!(view.content, "v7 content");
    assert_eq!(view.content_hash, view.version_hash);
    assert_eq!(view.doc_id, "contract-q3");
    assert_eq!(view.title, "Q3 contract");
    assert_eq!(view.route.len(), 3);
    assert_eq!(view.current_step, 0);
}

#[test]
fn revision_is_tenant_scoped() {
    let (store, id) = store_with_contract();
    let error = store
        .revision(TENANT_B, id, "alice")
        .expect_err("other tenant");
    assert_eq!(error, "approval not found");
}

#[test]
fn revision_is_not_found_for_unknown_id() {
    let store = ApprovalStore::new();
    let error = store
        .revision(TENANT_A, user(99), "alice")
        .expect_err("unknown record");
    assert_eq!(error, "approval not found");
}

#[test]
fn revision_is_limited_to_the_owner_and_route() {
    let (store, id) = store_with_contract();
    let owner = store
        .revision(TENANT_A, id, "author")
        .expect("owner reads the revision");
    assert_eq!(owner.content, "v7 content");
    let outsider = store
        .revision(TENANT_A, id, "mallory")
        .expect_err("unrelated tenant member");
    assert_eq!(outsider, "not_authorized");
}

#[test]
fn routed_content_change_keeps_the_approved_revision() {
    let (store, id) = store_with_contract();
    let updated = store
        .update_content(TENANT_A, id, "v8 content")
        .expect("update content");
    assert_eq!(updated.status, ApprovalStatus::Invalidated);
    let view = store
        .revision(TENANT_A, id, "alice")
        .expect("revision view");
    // The review point must still show the text the route was created on.
    assert_eq!(view.content, "v7 content");
    assert_eq!(view.content_hash, updated.version_hash);
}

#[test]
fn draft_edit_moves_the_revision_baseline() {
    let store = ApprovalStore::new();
    let record = store
        .create(
            TENANT_A,
            "draft-doc",
            "contract",
            "Draft",
            "author",
            "draft v1",
        )
        .expect("create");
    let updated = store
        .update_content(TENANT_A, record.id, "draft v2")
        .expect("update content");
    assert_eq!(updated.status, ApprovalStatus::Draft);
    let view = store
        .revision(TENANT_A, record.id, "author")
        .expect("revision view");
    assert_eq!(view.content, "draft v2");
    assert_eq!(view.content_hash, updated.version_hash);
}
