//! Offline tests for the browser bookmarks/history library and fixture (#4728).

use super::*;

fn branch(seed: u128) -> Uuid {
    Uuid::from_u128(seed)
}

fn owner(user: u128, branch_seed: u128) -> SessionOwner {
    SessionOwner {
        owner_user_id: Uuid::from_u128(user),
        org_id: Some(Uuid::from_u128(0xaaaa)),
        branch_id: Some(branch(branch_seed)),
    }
}

fn ts(seconds: i64) -> DateTime<Utc> {
    match DateTime::<Utc>::from_timestamp(seconds, 0) {
        Some(value) => value,
        None => DateTime::UNIX_EPOCH,
    }
}

#[test]
fn fixture_ids_are_deterministic_and_branch_scoped() {
    let first = fixture_id(SAMPLE_BRANCH_ID, "bookmark:example-home");
    assert_eq!(first, fixture_id(SAMPLE_BRANCH_ID, "bookmark:example-home"));
    assert_ne!(first, fixture_id(branch(1), "bookmark:example-home"));
    assert_ne!(
        first,
        fixture_id(SAMPLE_BRANCH_ID, "bookmark:rust-home")
    );
    assert_eq!(FIXTURE_VERSION, "browser-mvp-v1");
}

#[test]
fn fixture_seed_is_idempotent_and_preserves_user_records() {
    let mut library = BrowserLibrary::default();
    let Ok((user_bookmark, inserted)) = library.add_bookmark(
        "https://example.org/notes",
        Some("Notes"),
        ts(1_700_000_000),
    ) else {
        assert_eq!("bookmark", "accepted", "fixture test bookmark failed");
        return;
    };
    assert!(inserted);

    let first = library.seed_fixture(SAMPLE_BRANCH_ID);
    assert_eq!(first.fixture, FIXTURE_VERSION);
    assert_eq!(first.branch_id, SAMPLE_BRANCH_ID);
    assert_eq!(first.bookmarks_inserted, SAMPLE_BOOKMARKS.len());
    assert_eq!(first.history_inserted, SAMPLE_HISTORY.len());
    assert!(library
        .bookmarks
        .iter()
        .any(|item| item.id == user_bookmark.id));
    assert!(library.bookmarks.iter().any(|item| item.fixture));
    assert!(library.history.iter().any(|item| item.fixture));

    let count_bookmarks = library.bookmarks.len();
    let count_history = library.history.len();
    let second = library.seed_fixture(SAMPLE_BRANCH_ID);
    assert_eq!(second.bookmarks_inserted, 0);
    assert_eq!(second.history_inserted, 0);
    assert_eq!(library.bookmarks.len(), count_bookmarks);
    assert_eq!(library.history.len(), count_history);
}

#[test]
fn fixture_entries_use_deterministic_branch_scoped_ids() {
    let mut first = BrowserLibrary::default();
    let mut other = BrowserLibrary::default();
    first.seed_fixture(SAMPLE_BRANCH_ID);
    other.seed_fixture(branch(99));
    let bookmark = first
        .bookmarks
        .iter()
        .find(|item| item.url == SAMPLE_BOOKMARKS[0].url)
        .map(|item| item.id);
    assert_eq!(bookmark, Some(fixture_id(
        SAMPLE_BRANCH_ID,
        &format!("bookmark:{}", SAMPLE_BOOKMARKS[0].key),
    )));
    let other_ids: Vec<Uuid> = other.bookmarks.iter().map(|item| item.id).collect();
    for item in &first.bookmarks {
        assert!(!other_ids.contains(&item.id));
    }
}

#[test]
fn bookmark_add_is_idempotent_and_rejects_unsafe_urls() {
    let mut library = BrowserLibrary::default();
    let Ok((first, created)) = library.add_bookmark(
        "https://example.com/docs",
        Some("Docs"),
        ts(1_700_000_000),
    ) else {
        assert_eq!("bookmark", "accepted", "bookmark failed");
        return;
    };
    assert!(created);
    assert_eq!(first.title, "Docs");

    let Ok((again, created_again)) = library.add_bookmark(
        "https://example.com/docs",
        Some("Changed title"),
        ts(1_700_000_010),
    ) else {
        assert_eq!("bookmark", "accepted", "bookmark failed");
        return;
    };
    assert!(!created_again);
    assert_eq!(again.id, first.id);
    assert_eq!(again.title, "Docs");
    assert_eq!(library.bookmarks.len(), 1);

    for bad in [
        "",
        "javascript:alert(1)",
        "file:///etc/passwd",
        "http://127.0.0.1:8080/admin",
        "http://localhost/",
    ] {
        assert!(library.add_bookmark(bad, None, ts(1_700_000_020)).is_err());
    }
    assert_eq!(library.bookmarks.len(), 1);
    assert!(library.remove_bookmark(first.id));
    assert!(!library.remove_bookmark(first.id));
}

#[test]
fn history_dedupes_urls_updates_title_and_caps_entries() {
    let mut library = BrowserLibrary::default();
    let Ok((first, created)) = library.record_visit(
        "https://example.com/",
        Some("Example"),
        ts(1_700_000_000),
    ) else {
        assert_eq!("visit", "recorded", "visit failed");
        return;
    };
    assert!(created);
    let Ok((again, created_again)) = library.record_visit(
        "https://example.com/",
        Some("Example Domain"),
        ts(1_700_000_100),
    ) else {
        assert_eq!("visit", "recorded", "visit failed");
        return;
    };
    assert!(!created_again);
    assert_eq!(again.id, first.id);
    assert_eq!(again.title, "Example Domain");
    assert_eq!(library.history.len(), 1);

    for index in 0..(MAX_HISTORY + 5) {
        let url = format!("https://example.com/page-{index}");
        assert!(library.record_visit(&url, None, ts(1_700_001_000 + index as i64)).is_ok());
    }
    assert_eq!(library.history.len(), MAX_HISTORY);
    let removed = library.history[0].id;
    assert!(library.remove_history(removed));
    let remaining = library.history.len();
    assert_eq!(remaining, MAX_HISTORY - 1);
    assert_eq!(library.clear_history(), remaining);
    assert!(library.history.is_empty());
}

#[test]
fn library_scopes_are_isolated_by_owner_and_branch() {
    let alice = owner(0x11, 0x21);
    let bob = owner(0x12, 0x21);
    let other_branch = owner(0x11, 0x22);
    assert!(add_bookmark_for(&alice, "https://example.org/a", Some("A"), ts(10)).is_ok());
    assert!(list_bookmarks_for(&bob).is_empty());
    assert!(list_bookmarks_for(&other_branch).is_empty());
    assert_eq!(list_bookmarks_for(&alice).len(), 1);
    assert!(record_visit_for(&alice, "https://example.org/a", Some("A"), ts(20)).is_ok());
    assert!(list_history_for(&bob).is_empty());
    assert_eq!(list_history_for(&alice).len(), 1);
}

#[test]
fn sample_branch_auto_seeds_on_listing_and_explicit_seed_reports_rows() {
    let sample_branch = SAMPLE_BRANCH_ID;
    let sample_owner = owner(0x31, 0x32);
    let mut seeded_owner = sample_owner.clone();
    seeded_owner.branch_id = Some(sample_branch);

    let (report, bookmarks, history) = seed_fixture_for(&seeded_owner);
    assert_eq!(report.branch_id, sample_branch);
    assert_eq!(report.bookmarks_inserted, SAMPLE_BOOKMARKS.len());
    assert_eq!(report.history_inserted, SAMPLE_HISTORY.len());
    assert_eq!(bookmarks.len(), SAMPLE_BOOKMARKS.len());
    assert_eq!(history.len(), SAMPLE_HISTORY.len());

    let listed_bookmarks = list_bookmarks_for(&seeded_owner);
    let listed_history = list_history_for(&seeded_owner);
    assert_eq!(listed_bookmarks.len(), SAMPLE_BOOKMARKS.len());
    assert_eq!(listed_history.len(), SAMPLE_HISTORY.len());
}
