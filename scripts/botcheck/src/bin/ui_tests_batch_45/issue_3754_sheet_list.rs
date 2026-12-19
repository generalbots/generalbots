use super::sheet_model::{SheetApp, Workbook};
use super::support::{require_match, require_text, suite};

fn seed(id: &str, name: &str, updated_at: &str) -> Workbook {
    Workbook::new(id, name, updated_at)
}

#[test]
fn sheet_list_sources_pin_the_catalogue_merge_contract() {
    let sidebar_a = suite("sheet/sheet-inline/01_sidebar_a.js");
    let sidebar_b = suite("sheet/sheet-inline/01_sidebar_b.js");

    require_text(
        &sidebar_a,
        "function _sheetNormalizeWorkbooks(items)",
        "list normalization exists",
    );
    require_text(
        &sidebar_a,
        "function _sheetMergePersistedWorkbooks(state, items)",
        "persisted-save merge exists",
    );
    require_text(
        &sidebar_a,
        "if (!item || !_sheetIsRealWorkbookId(item.id)) return;",
        "catalogue hides sentinel ids",
    );
    require_text(
        &sidebar_a,
        "if (!state || state.listSeq !== seq) return;",
        "stale list response guard",
    );
    require_text(
        &sidebar_a,
        "state.listSeq = (state.listSeq || 0) + 1;",
        "saves bump list generation",
    );
    require_text(
        &sidebar_b,
        "if (j.fidelity === \"not_written\") return false;",
        "not_written save is rejected",
    );
    require_text(&sidebar_a, "ss-list-error", "list error region");
    require_text(&sidebar_a, "ss-list-retry", "list retry control");
    require_text(
        &sidebar_a,
        "function renameSheet(arg)",
        "rename entry point exists",
    );
    require_match(
        &sidebar_a,
        r"(?s)function renameSheet\(arg\).*?_sheetUpsertWorkbookCard\(ctx,",
        "rename updates the same card in place",
    );
    require_match(
        &sidebar_a,
        r"(?s)function renameSheet\(arg\).*?\.catch\(function\(err\)",
        "rejected rename has an error path that skips the upsert",
    );
    require_text(
        &sidebar_b,
        "async function saveSheet(arg)",
        "save entry point exists",
    );
    require_match(
        &sidebar_b,
        r"(?s)async function saveSheet\(arg\).*?_sheetUpsertWorkbookCard\(ctx,",
        "acknowledged save updates the originating card",
    );
}

#[test]
fn save_appears_fresh_in_originating_window_only_and_refetch_keeps_one_row() {
    let mut app = SheetApp::new();
    app.add_window("sheet-a", Some("draft-3754"), "Synthetic 3754");
    app.add_window("sheet-b", Some("old-b"), "Another workbook");

    let list_a = app.begin_list("sheet-a");
    let list_b = app.begin_list("sheet-b");
    app.respond_list(
        list_a,
        vec![seed("old-a", "Budget", "2026-01-01T00:00:00Z")],
    );
    app.respond_list(
        list_b,
        vec![seed("old-b", "Another workbook", "2026-01-02T00:00:00Z")],
    );
    assert_eq!(app.card_ids("sheet-a").join(","), "old-a");
    assert_eq!(app.card_ids("sheet-b").join(","), "old-b");

    let saved = app.save(
        "sheet-a",
        true,
        Some("new-3754"),
        None,
        false,
        true,
    );
    assert!(saved);
    assert_eq!(app.card_ids("sheet-a")[0], "new-3754");
    assert_eq!(
        app.card_ids("sheet-a")
            .iter()
            .filter(|id| id.as_str() == "new-3754")
            .count(),
        1
    );
    assert_eq!(app.card_names("sheet-a")[0], "Synthetic 3754");
    assert!(!app.card_ids("sheet-b").iter().any(|id| id.as_str() == "new-3754"));

    let refetch = app.begin_list("sheet-a");
    assert_eq!(app.card_ids("sheet-a")[0], "new-3754");
    app.respond_list(
        refetch,
        vec![
            seed("old-a", "Budget", "2026-01-01T00:00:00Z"),
            seed("new-3754", "Synthetic 3754", "2026-12-14T10:00:00Z"),
        ],
    );
    assert_eq!(app.card_ids("sheet-a")[0], "new-3754");
    assert_eq!(
        app.card_ids("sheet-a")
            .iter()
            .filter(|id| id.as_str() == "new-3754")
            .count(),
        1
    );
    assert_eq!(app.card_names("sheet-a")[0], "Synthetic 3754");
}

#[test]
fn stale_list_response_cannot_drop_the_saved_row() {
    let mut app = SheetApp::new();
    app.add_window("sheet-a", Some("draft-3754"), "Synthetic 3754");
    let initial = app.begin_list("sheet-a");
    app.respond_list(
        initial,
        vec![seed("old-a", "Budget", "2026-01-01T00:00:00Z")],
    );

    let stale = app.begin_list("sheet-a");
    let saved = app.save(
        "sheet-a",
        true,
        Some("new-3754"),
        None,
        false,
        true,
    );
    assert!(saved, "save completes while old list is in flight");
    assert!(app.card_ids("sheet-a").iter().any(|id| id.as_str() == "new-3754"));

    app.respond_list(
        stale,
        vec![seed("old-a", "Budget", "2026-01-01T00:00:00Z")],
    );
    assert_eq!(app.card_ids("sheet-a")[0], "new-3754");
    assert_eq!(
        app.card_ids("sheet-a")
            .iter()
            .filter(|id| id.as_str() == "new-3754")
            .count(),
        1
    );
    assert!(app.card_ids("sheet-a").iter().any(|id| id.as_str() == "old-a"));
}

#[test]
fn list_failure_keeps_saved_row_and_retry_only_refetches_the_list() {
    let mut app = SheetApp::new();
    app.add_window("sheet-a", Some("draft-3754"), "Synthetic 3754");
    let initial = app.begin_list("sheet-a");
    app.respond_list(
        initial,
        vec![seed("old-a", "Budget", "2026-01-01T00:00:00Z")],
    );

    assert!(app.save(
        "sheet-a",
        true,
        Some("new-3754"),
        None,
        false,
        true,
    ));
    let saves_after_save = app.saves.len();

    let pending = app.begin_list("sheet-a");
    app.respond_list_error(pending, "catalogue unavailable");
    assert_eq!(
        app.card_ids("sheet-a")
            .iter()
            .filter(|id| id.as_str() == "new-3754")
            .count(),
        1,
        "failed list keeps the already-saved card visible"
    );
    assert_eq!(
        app.catalogs["sheet-a"].list_error.as_deref(),
        Some("catalogue unavailable"),
        "failed list is shown separately from the save result"
    );
    assert_eq!(app.saves.len(), saves_after_save, "failure does not resave");

    let retry = app.retry_list("sheet-a");
    assert_eq!(app.pending_lists.len(), 3, "Retry issues a new list read");
    assert_eq!(app.saves.len(), saves_after_save, "Retry does not touch save");
    app.respond_list(
        retry,
        vec![
            seed("old-a", "Budget", "2026-01-01T00:00:00Z"),
            seed("new-3754", "Synthetic 3754", "2026-12-14T10:00:00Z"),
        ],
    );
    assert!(app.catalogs["sheet-a"].list_error.is_none());
    assert_eq!(app.card_ids("sheet-a")[0], "new-3754");
}

#[test]
fn rename_updates_same_card_and_rejected_rename_changes_nothing() {
    let mut app = SheetApp::new();
    app.add_window("sheet-a", Some("old-a"), "Budget");
    let initial = app.begin_list("sheet-a");
    app.respond_list(
        initial,
        vec![seed("old-a", "Budget", "2026-01-01T00:00:00Z")],
    );

    assert!(app.rename("sheet-a", "Budget 2027", true, Some("old-a")));
    assert_eq!(
        app.card_ids("sheet-a")
            .iter()
            .filter(|id| id.as_str() == "old-a")
            .count(),
        1
    );
    assert_eq!(app.card_names("sheet-a")[0], "Budget 2027");
    assert!(!app.card_names("sheet-a").iter().any(|name| name.as_str() == "Budget"));

    assert!(!app.rename("sheet-a", "Rejected title", false, None));
    assert_eq!(app.card_names("sheet-a")[0], "Budget 2027");
    assert_eq!(app.card_ids("sheet-a").len(), 1);
}

#[test]
fn not_written_is_not_listed_and_empty_account_keeps_header() {
    let mut app = SheetApp::new();
    app.add_window("sheet-a", Some("draft-3754"), "Not on disk");
    let initial = app.begin_list("sheet-a");
    app.respond_list(initial, vec![]);
    assert!(app.card_ids("sheet-a").is_empty());
    assert!(app.has_sidebar_header);

    let saved = app.save(
        "sheet-a",
        true,
        Some("draft-3754"),
        Some("Not written"),
        true,
        true,
    );
    assert!(!saved, "not_written save is not reported as persisted");
    assert!(
        app.card_ids("sheet-a").is_empty(),
        "not_written save must not add a My Sheets row"
    );
}
