use super::support::OrAssert;
use super::draft_restore_model::{
    apply_identity, clear_all, current_scope, now_ms, DocsTab, DraftTab, MemoryStorage, A,
    A_OTHER_BRANCH, B, DOC_ID, DRAFT_KEY,
};
use super::support::{require_text, suite};
use serde_json::{json, Value};

const DOCS_SAVE: &str = "docs/modules/02_save.js";
const SLIDES_COLLAB: &str = "slides/slides-collab.js";

#[test]
fn original_editor_recovers_draft_and_metadata_after_restart() {
    let mut local = MemoryStorage::default();
    let mut session = MemoryStorage::default();
    let mut first = DraftTab::load_tab(&mut local, &mut session, Some(&A), true, None);
    assert!(
        first.save(
            &mut local,
            "docs:doc-3723",
            "<p>Offline edit</p>",
            Some("Renamed offline")
        ),
        "user A stores an offline draft"
    );
    let stored: Value =
        serde_json::from_str(&local.get(DRAFT_KEY).or_assert("stored draft")).or_assert("draft JSON");
    assert_eq!(stored["v"], json!(2), "record carries schema version 2");
    assert_eq!(stored["s"], json!("o1|b1|u1"), "record carries full identity scope");
    assert!(
        stored["t"].as_f64().map(|value| value > 0.0).unwrap_or(false),
        "record carries a write time"
    );
    assert_eq!(stored["title"], json!("Renamed offline"), "pending rename travels with body");

    let mut restarted = DraftTab::load_tab(&mut local, &mut session, Some(&A), true, None);
    let draft = restarted.load(&mut local, "docs:doc-3723").or_assert("recovered draft");
    assert_eq!(draft["c"], json!("<p>Offline edit</p>"), "recovered body");
    assert_eq!(draft["title"], json!("Renamed offline"), "recovered rename");
    let (state, _) = restarted.load_state(&mut local, "docs:doc-3723");
    assert_eq!(state, "ok", "recovery reported as available");
}

#[test]
fn sign_out_disposes_drafts_and_keeps_device_theme() {
    let mut local = MemoryStorage::new(&[("gb-theme", "dark")]);
    let mut session = MemoryStorage::default();
    let mut tab = DraftTab::load_tab(&mut local, &mut session, Some(&A), true, None);
    assert!(tab.save(&mut local, "docs:doc-3723", "<p>Secret A body</p>", None));
    let cleared = clear_all(&mut local, &mut session);
    assert!(cleared.iter().any(|key| key == DRAFT_KEY), "sign-out reports removed draft");
    assert!(local.draft_keys().is_empty(), "no local draft survives sign-out");
    assert_eq!(local.get("gb-theme").as_deref(), Some("dark"), "theme preference survives");
    let mut original = DraftTab::load_tab(&mut local, &mut session, Some(&A), true, None);
    assert!(original.load(&mut local, "docs:doc-3723").is_none(), "disposed draft not recovered");
    assert_eq!(original.load_state(&mut local, "docs:doc-3723").0, "missing");
}

#[test]
fn second_user_after_sign_out_is_isolated_both_directions() {
    let mut local = MemoryStorage::default();
    let mut session = MemoryStorage::default();
    let mut user_a = DraftTab::load_tab(&mut local, &mut session, Some(&A), true, None);
    assert!(user_a.save(&mut local, "docs:doc-3723", "<p>Secret A body</p>", None));
    clear_all(&mut local, &mut session);

    let mut user_b = DraftTab::load_tab(&mut local, &mut session, Some(&B), true, None);
    assert!(user_b.load(&mut local, "docs:doc-3723").is_none(), "B reads nothing after A signs out");
    assert_eq!(user_b.load_state(&mut local, "docs:doc-3723").0, "missing");
    assert!(user_b.save(&mut local, "docs:doc-3723", "<p>B body</p>", None));
    let stored: Value = serde_json::from_str(&local.get(DRAFT_KEY).or_assert("B draft")).or_assert("json");
    assert_eq!(stored["s"], json!("o1|b1|u2"), "B draft scoped to B");
    assert!(user_a.load(&mut local, "docs:doc-3723").is_none(), "A cannot read B draft");
    assert_eq!(user_a.load_state(&mut local, "docs:doc-3723").0, "other-user");
}

#[test]
fn crash_then_second_user_purges_draft_and_refuses_stale_write() {
    let mut local = MemoryStorage::default();
    let mut session = MemoryStorage::default();
    let mut tab_a = DraftTab::load_tab(&mut local, &mut session, Some(&A), true, None);
    assert!(tab_a.save(&mut local, "docs:doc-3723", "<p>Secret A body</p>", None));

    let mut tab_b = DraftTab::load_tab(&mut local, &mut session, Some(&B), true, None);
    assert_eq!(current_scope(&local), "o1|b1|u2", "B claims profile");
    assert!(local.draft_keys().is_empty(), "identity switch purges A draft");
    assert!(tab_b.load(&mut local, "docs:doc-3723").is_none(), "B cannot read purged draft");
    assert!(
        !tab_a.save(&mut local, "docs:doc-3723", "<p>A late queued write</p>", None),
        "A stale write refused"
    );
    assert!(local.draft_keys().is_empty(), "late write cannot resurrect A draft");
}

#[test]
fn changed_branch_scope_disposes_draft() {
    let mut local = MemoryStorage::default();
    let mut session = MemoryStorage::default();
    let mut tab = DraftTab::load_tab(&mut local, &mut session, Some(&A), true, None);
    assert!(tab.save(&mut local, "docs:doc-3723", "<p>Branch one body</p>", None));
    let switched = apply_identity(&mut local, &mut session, &A_OTHER_BRANCH);
    assert!(switched.changed, "branch change is an identity change");
    assert!(
        switched.cleared.iter().any(|key| key == DRAFT_KEY),
        "branch change removes draft"
    );
    assert!(
        tab.load(&mut local, "docs:doc-3723").is_none(),
        "branch-one draft unavailable in branch two"
    );
}

#[test]
fn expired_draft_is_removed_and_explained_without_content() {
    let old = now_ms() - 60 * 60 * 1000;
    let expired = json!({
        "v": 2,
        "t": old,
        "c": "<p>Expired body</p>",
        "s": "o1|b1|u1"
    })
    .to_string();
    let mut local = MemoryStorage::new(&[(DRAFT_KEY, expired.as_str())]);
    let mut session = MemoryStorage::default();
    let mut tab = DraftTab::load_tab(&mut local, &mut session, Some(&A), true, Some(1000));
    assert_eq!(tab.ttl_ms(), 1000, "policy TTL configurable");
    assert_eq!(tab.load_state(&mut local, "docs:doc-3723").0, "expired");
    assert!(local.get(DRAFT_KEY).is_none(), "expired draft removed");
    assert!(tab.load(&mut local, "docs:doc-3723").is_none(), "expired draft never restored");

    let mut docs_local = MemoryStorage::new(&[(DRAFT_KEY, expired.as_str())]);
    let mut docs = DocsTab::boot(&mut docs_local, &A, Some(1000));
    let banner = docs.check_doc_draft_on_load(&mut docs_local, DOC_ID);
    assert!(banner.contains("expired"), "docs prompt explains expiry: {banner}");
    assert!(!banner.contains("Expired body"), "explanation never prints draft content");
}

#[test]
fn legacy_unscoped_records_never_cross_users() {
    let legacy = json!({
        "t": now_ms(),
        "c": "<p>Legacy A body</p>"
    })
    .to_string();
    let legacy_key = "gb-offline-draft:docs:legacy";
    let mut local = MemoryStorage::new(&[(legacy_key, legacy.as_str())]);
    let mut session = MemoryStorage::default();
    let mut user_a = DraftTab::load_tab(&mut local, &mut session, Some(&A), true, None);
    assert!(user_a.load(&mut local, "docs:legacy").is_none(), "legacy not restored to first user");
    assert_eq!(user_a.load_state(&mut local, "docs:legacy").0, "legacy");
    assert!(
        local.get(legacy_key).unwrap_or_default().contains("Legacy A body"),
        "unscoped record kept for explanation, not loaded"
    );

    let mut docs_local = MemoryStorage::new(&[(legacy_key, legacy.as_str())]);
    let mut docs = DocsTab::boot(&mut docs_local, &A, None);
    let banner = docs.check_doc_draft_on_load(&mut docs_local, "legacy");
    assert!(banner.contains("older version"), "docs prompt explains legacy draft: {banner}");
    assert!(!banner.contains("Legacy A body"), "legacy explanation never prints content");

    let mut user_b = DraftTab::load_tab(&mut local, &mut session, Some(&B), true, None);
    assert!(user_b.load(&mut local, "docs:legacy").is_none(), "legacy never handed to next user");
    assert_ne!(user_b.load_state(&mut local, "docs:legacy").0, "ok");
}

#[test]
fn previous_version_scoped_record_still_recovers() {
    let record = json!({
        "t": now_ms(),
        "c": "<p>v1 body</p>",
        "s": "o1|b1|u1"
    })
    .to_string();
    let mut local = MemoryStorage::new(&[("gb-offline-draft:docs:v1", record.as_str())]);
    let mut session = MemoryStorage::default();
    let mut tab = DraftTab::load_tab(&mut local, &mut session, Some(&A), true, None);
    let draft = tab.load(&mut local, "docs:v1").or_assert("v1 scoped record recovers");
    assert_eq!(draft["c"], json!("<p>v1 body</p>"));
}

#[test]
fn draft_without_verified_owner_is_refused() {
    let mut local = MemoryStorage::default();
    let mut session = MemoryStorage::default();
    let mut tab = DraftTab::load_tab(&mut local, &mut session, None, false, None);
    assert!(!tab.save(&mut local, "docs:doc-3723", "<p>No owner</p>", None));
    assert!(local.draft_keys().is_empty(), "no ownerless draft stored");
    assert_eq!(tab.load_state(&mut local, "docs:doc-3723").0, "missing");
}

#[test]
fn corrupt_and_newer_records_never_paint_false_recovery() {
    let future = json!({
        "v": 99,
        "t": now_ms(),
        "c": "<p>Future body</p>",
        "s": "o1|b1|u1"
    })
    .to_string();
    let mut local = MemoryStorage::new(&[
        ("gb-offline-draft:docs:bad", "{not json"),
        ("gb-offline-draft:docs:future", future.as_str()),
    ]);
    let mut session = MemoryStorage::default();
    let mut tab = DraftTab::load_tab(&mut local, &mut session, Some(&A), true, None);
    assert_eq!(tab.load_state(&mut local, "docs:bad").0, "corrupt");
    assert!(local.get("gb-offline-draft:docs:bad").is_none(), "corrupt record removed");
    assert!(tab.load(&mut local, "docs:future").is_none(), "newer record not restored");
    assert_eq!(tab.load_state(&mut local, "docs:future").0, "newer");
    assert!(
        local.get("gb-offline-draft:docs:future").is_some(),
        "newer record preserved for a later upgrade"
    );
}

#[test]
fn docs_prompt_never_acknowledges_another_users_draft() {
    let record = json!({
        "v": 2,
        "t": now_ms(),
        "c": "<p>B secret body</p>",
        "s": "o1|b1|u2"
    })
    .to_string();
    let mut local = MemoryStorage::new(&[(DRAFT_KEY, record.as_str())]);
    let mut docs = DocsTab::boot(&mut local, &A, None);
    let banner = docs.check_doc_draft_on_load(&mut local, DOC_ID);
    assert!(banner.is_empty(), "A gets no prompt about B's draft");
    assert!(
        local.get(DRAFT_KEY).unwrap_or_default().contains("B secret body"),
        "other user's draft not deleted by A read"
    );
}

#[test]
fn editors_use_classified_store_and_explain_legacy_drafts() {
    let docs = suite(DOCS_SAVE);
    let slides = suite(SLIDES_COLLAB);
    require_text(&docs, "loadState", "docs loader asks store for draft state");
    require_text(&slides, "loadState", "slides loader asks store for draft state");
    require_text(&docs, "older version", "docs loader explains legacy drafts");
    require_text(&slides, "older version", "slides loader explains legacy drafts");
    let draft = suite("js/offline-draft.js");
    require_text(&draft, "var RECORD_VERSION = 2;", "draft schema version");
    require_text(&draft, "var DEFAULT_TTL_MS = 7 * 24 * 60 * 60 * 1000;", "default draft TTL");
    require_text(&draft, "if (!capturedScope) return false;", "ownerless write refused");
    require_text(&draft, "record.s !== readerScope()", "other-user read blocked");
    let isolation = suite("js/session-isolation.js");
    require_text(&isolation, "function applyIdentity(user) {", "identity change entry point");
    require_text(&isolation, "function clearAll() {", "sign-out disposal entry point");
}
