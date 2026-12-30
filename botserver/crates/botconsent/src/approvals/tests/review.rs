//! Private review point regressions (#3612).

use super::*;

fn review_store() -> (ApprovalStore, Uuid) {
    let store = ApprovalStore::new();
    let record = store
        .create(
            TENANT_A,
            "contract-q3",
            "contract",
            "Q3 contract",
            "author",
            "v7 content",
        )
        .expect("create");
    store
        .set_route(TENANT_A, record.id, contract_route(), "Please review", None)
        .expect("route");
    (store, record.id)
}

#[test]
fn private_notes_are_scoped_to_one_case_and_one_actor() {
    let (store, first) = review_store();
    let second = store
        .create(TENANT_A, "invoice-42", "invoice", "Invoice", "author", "amount")
        .expect("second case");
    store
        .set_route(TENANT_A, second.id, contract_route(), "", None)
        .expect("route second");

    store
        .save_private_note(
            TENANT_A,
            first,
            "alice",
            "check clause 4",
            "v7",
            0,
        )
        .expect("save first note");

    let mine = store.review(TENANT_A, first, "alice").expect("alice review");
    assert_eq!(
        mine.private_note.as_ref().map(|note| note.text.as_str()),
        Some("check clause 4")
    );

    let peer = store.review(TENANT_A, first, "bob").expect("bob review");
    assert!(peer.private_note.is_none(), "another reviewer sees no note");

    let other_case = store
        .review(TENANT_A, second.id, "alice")
        .expect("other case review");
    assert!(
        other_case.private_note.is_none(),
        "notes never travel between cases"
    );
}

#[test]
fn a_note_survives_a_session_refresh_for_the_same_case() {
    let (store, id) = review_store();
    store
        .save_private_note(TENANT_A, id, "alice", "unfinished reasoning", "v7", 0)
        .expect("save");
    // A refresh is a fresh read of the same server-side key: the text and the
    // revision it was written against are restored, not re-based.
    let restored = store.review(TENANT_A, id, "alice").expect("review");
    let note = restored.private_note.expect("note restored");
    assert_eq!(note.text, "unfinished reasoning");
    assert_eq!(note.revision, "v7");
    assert_eq!(note.decision_count, 0);
}

#[test]
fn peer_decision_preserves_the_note_and_requires_a_renewed_review() {
    let (store, id) = review_store();
    let revision = store.get(TENANT_A, id).expect("get").expect("record").version_hash;
    store
        .save_private_note(TENANT_A, id, "alice", "still checking", &revision, 0)
        .expect("save");
    store
        .acknowledge_review(TENANT_A, id, "alice", &revision, 0)
        .expect("alice acknowledges");
    store
        .decide(
            TENANT_A,
            id,
            "bob",
            DecisionKind::Approve,
            "",
            "looks good",
            None,
        )
        .expect("bob decides");

    let view = store.review(TENANT_A, id, "alice").expect("review");
    assert_eq!(
        view.private_note.as_ref().map(|note| note.text.as_str()),
        Some("still checking"),
        "authorized working text is preserved"
    );
    assert!(view.comparison.other_reviewer_acted);
    assert!(view.comparison.note_stale, "one more decision than the note");
    assert!(view.requires_review);
    assert_eq!(view.comparison.new_decisions.len(), 1);
    assert_eq!(view.comparison.new_decisions[0].actor, "bob");
    assert_eq!(
        store.ensure_renewed_review(TENANT_A, id, "alice"),
        Err("review_required".to_string())
    );
    assert_eq!(
        store.acknowledge_review(TENANT_A, id, "alice", &revision, 0),
        Err("stale_review".to_string())
    );

    let renewed = store
        .acknowledge_review(TENANT_A, id, "alice", &revision, 1)
        .expect("renewed review");
    assert!(!renewed.requires_review);
    assert!(renewed.comparison.new_decisions.is_empty());
    assert!(
        renewed
            .permitted_actions
            .iter()
            .any(|action| action == "approve")
    );
    assert_eq!(
        store.ensure_renewed_review(TENANT_A, id, "alice"),
        Ok(())
    );
}

#[test]
fn a_new_revision_keeps_the_note_and_shows_a_comparison() {
    // Only drafts adopt edited content as their next revision. A routed
    // approval keeps its signed baseline and is invalidated on edit.
    let store = ApprovalStore::new();
    let draft = store
        .create(TENANT_A, "contract-q3", "contract", "Q3 contract", "author", "v7 content")
        .expect("draft");
    let id = draft.id;
    let revision = draft.version_hash;
    store
        .save_private_note(TENANT_A, id, "alice", "clause 4 is risky", &revision, 0)
        .expect("save");
    store
        .acknowledge_review(TENANT_A, id, "alice", &revision, 0)
        .expect("acknowledge");
    store
        .update_content(TENANT_A, id, "v8 content")
        .expect("edit draft");

    let view = store.review(TENANT_A, id, "alice").expect("review");
    assert_eq!(
        view.private_note.as_ref().map(|note| note.text.as_str()),
        Some("clause 4 is risky")
    );
    assert!(view.comparison.revision_changed);
    assert!(view.comparison.note_stale);
    assert!(view.requires_review);
    assert_eq!(store.ensure_renewed_review(TENANT_A, id, "alice"), Err("review_required".to_string()));
}

#[test]
fn discarding_a_note_never_touches_the_case_or_the_trail() {
    let (store, id) = review_store();
    store
        .save_private_note(TENANT_A, id, "alice", "temporary", "v7", 0)
        .expect("save");
    let before = store.get(TENANT_A, id).expect("get").expect("record");
    let view = store
        .clear_private_note(TENANT_A, id, "alice")
        .expect("clear");
    assert!(view.private_note.is_none());
    assert!(view.comparison.new_decisions.is_empty());
    let after = store.get(TENANT_A, id).expect("get").expect("record");
    assert_eq!(before.decisions.len(), after.decisions.len());
    assert_eq!(before.status, after.status);
}

#[test]
fn review_state_never_leaks_across_tenants() {
    let (store, id) = review_store();
    store
        .save_private_note(TENANT_A, id, "alice", "tenant-a only", "v7", 0)
        .expect("save");
    assert_eq!(
        store.review(TENANT_B, id, "alice"),
        Err("approval not found".to_string())
    );
}

#[test]
fn note_size_is_bounded() {
    let (store, id) = review_store();
    let oversized = "x".repeat(10_001);
    assert_eq!(
        store.save_private_note(TENANT_A, id, "alice", &oversized, "v7", 0),
        Err("note_too_long".to_string())
    );
}
