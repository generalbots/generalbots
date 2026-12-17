use super::support::OrAssert;
use super::sheet_model::{SheetApp, Workbook};
use super::support::{require_match, require_text, suite};

fn seed(id: &str, name: &str, updated_at: &str) -> Workbook {
    Workbook::new(id, name, updated_at)
}

#[test]
fn sheet_blank_window_sources_ask_for_a_real_draft_and_guard_the_binding() {
    let sidebar_a = suite("sheet/sheet-inline/01_sidebar_a.js");
    let sidebar_b = suite("sheet/sheet-inline/01_sidebar_b.js");
    let boot = suite("sheet/sheet-inline/02_boot.js");

    require_text(
        &sidebar_a,
        "function _sheetIsRealWorkbookId(id)",
        "real-id guard exists",
    );
    require_text(
        &sidebar_a,
        "value !== \"\" && value !== \"current\" && value !== \"loading\"",
        "sentinel ids are rejected",
    );
    require_text(
        &sidebar_a,
        "function _sheetUpsertWorkbookCard(ctx, item, previousId)",
        "sidebar upserts a saved row",
    );
    require_text(
        &sidebar_a,
        "state.listSeq = (state.listSeq || 0) + 1;",
        "save invalidates in-flight list requests",
    );
    require_text(
        &sidebar_a,
        "if (!state || state.listSeq !== seq) return;",
        "stale list responses are dropped",
    );
    require_text(
        &sidebar_b,
        "if (j.fidelity === \"not_written\") return false;",
        "not_written saves are not persisted",
    );
    require_text(&sidebar_a, "ss-list-error", "list error region");
    require_text(&sidebar_a, "ss-list-retry", "list retry control");
    require_text(
        &sidebar_a,
        "loadSidebar({ body: ctx.body, windowBody: ctx.body });",
        "retry only reloads the list",
    );

    require_text(&boot, "fetch('/api/sheet/new'", "boot requests a draft");
    require_text(&boot, "loadingSheetId: 'current'", "sentinel holds the scratch window");
    require_text(
        &boot,
        "if (!draft || !draft.id || !stillScratch()) return draft;",
        "late draft cannot steal an opened workbook",
    );
    require_text(
        &boot,
        "existingBound && typeof D.isRealSheetId === 'function' && D.isRealSheetId(existingBound)",
        "existing workbook skips draft creation",
    );
    require_match(
        &boot,
        r#"if \(!bucket \|\| !path\)\s*\{"#,
        "launcher path is the no-drive branch",
    );
}

#[test]
fn launcher_opens_a_real_draft_and_unsaved_draft_is_not_listed() {
    let mut app = SheetApp::new();
    app.add_window("sheet-launcher", None, "Untitled Spreadsheet");
    let draft = app
        .boot("sheet-launcher", None)
        .or_assert("launcher asks for a draft");
    assert_eq!(app.drafts.len(), 1, "one draft per opened window");
    assert_eq!(app.pending_lists.len(), 1, "My Sheets is read at the same time");
    assert_eq!(
        app.instances["sheet-launcher"].sheet_id, "current",
        "the sentinel holds the window until the draft answers"
    );

    assert!(app.respond_draft(draft, "draft-3754", "Untitled Spreadsheet"));
    let inst = &app.instances["sheet-launcher"];
    assert_eq!(inst.sheet_id, "draft-3754", "draft id is bound before first save");
    assert_eq!(app.initial_id.as_deref(), Some("draft-3754"));
    assert_eq!(inst.name_input, "Untitled Spreadsheet");
    assert_eq!(app.drafts.len(), 1, "one draft request");

    app.respond_list(0, vec![]);
    assert!(app.card_ids("sheet-launcher").is_empty(), "unsaved draft is not listed");
    assert!(app.has_sidebar_header, "the + New header stays mounted");
}

#[test]
fn saved_draft_appears_once_with_confirmed_name_and_newest_first() {
    let mut app = SheetApp::new();
    app.add_window("sheet-launcher", None, "Untitled Spreadsheet");
    let draft = app.boot("sheet-launcher", None).or_assert("draft request");
    assert!(app.respond_draft(draft, "draft-3754", "Untitled Spreadsheet"));
    app.respond_list(
        0,
        vec![seed("old-a", "Budget", "2026-01-01T00:00:00Z")],
    );
    assert_eq!(app.card_ids("sheet-launcher").join(","), "old-a");

    app.instances
        .get_mut("sheet-launcher")
        .or_assert("window")
        .name_input = "Synthetic 3754".to_string();
    let saved = app.save(
        "sheet-launcher",
        true,
        Some("draft-3754"),
        Some("Synthetic 3754"),
        false,
        true,
    );
    assert!(saved, "the draft save is acknowledged");
    assert_eq!(app.saves[0].get("id").map(String::as_str), Some("draft-3754"));
    assert_eq!(app.card_ids("sheet-launcher")[0], "draft-3754");
    assert_eq!(
        app.card_ids("sheet-launcher")
            .iter()
            .filter(|id| id.as_str() == "draft-3754")
            .count(),
        1,
        "the saved workbook appears exactly once"
    );
    assert_eq!(app.card_names("sheet-launcher")[0], "Synthetic 3754");

    let pending = app.begin_list("sheet-launcher");
    assert_eq!(app.card_ids("sheet-launcher")[0], "draft-3754");
    app.respond_list(
        pending,
        vec![
            seed("old-a", "Budget", "2026-01-01T00:00:00Z"),
            seed("draft-3754", "Synthetic 3754", "2020-01-01T00:00:00Z"),
        ],
    );
    assert_eq!(app.card_ids("sheet-launcher")[0], "draft-3754");
    assert_eq!(
        app.card_ids("sheet-launcher")
            .iter()
            .filter(|id| id.as_str() == "draft-3754")
            .count(),
        1,
        "refetched list does not duplicate the saved workbook"
    );
}

#[test]
fn stale_list_cannot_drop_the_saved_draft() {
    let mut app = SheetApp::new();
    app.add_window("sheet-launcher", None, "Untitled Spreadsheet");
    let draft = app.boot("sheet-launcher", None).or_assert("draft request");
    assert!(app.respond_draft(draft, "draft-3754", "Untitled Spreadsheet"));
    app.respond_list(
        0,
        vec![seed("old-a", "Budget", "2026-01-01T00:00:00Z")],
    );

    let stale = app.begin_list("sheet-launcher");
    app.instances
        .get_mut("sheet-launcher")
        .or_assert("window")
        .name_input = "Synthetic 3754".to_string();
    assert!(app.save(
        "sheet-launcher",
        true,
        Some("draft-3754"),
        Some("Synthetic 3754"),
        false,
        true,
    ));
    assert!(app
        .card_ids("sheet-launcher")
        .iter()
        .any(|id| id.as_str() == "draft-3754"));

    app.respond_list(
        stale,
        vec![seed("old-a", "Budget", "2026-01-01T00:00:00Z")],
    );
    assert_eq!(app.card_ids("sheet-launcher")[0], "draft-3754");
    assert_eq!(
        app.card_ids("sheet-launcher")
            .iter()
            .filter(|id| id.as_str() == "draft-3754")
            .count(),
        1
    );
    assert!(app.card_ids("sheet-launcher").iter().any(|id| id.as_str() == "old-a"));
}

#[test]
fn a_late_opened_workbook_wins_over_the_draft() {
    let mut app = SheetApp::new();
    app.add_window("sheet-launcher", None, "Untitled Spreadsheet");
    let draft = app.boot("sheet-launcher", None).or_assert("draft request");
    app.respond_list(0, vec![]);

    let inst = app.instances.get_mut("sheet-launcher").or_assert("window");
    assert!(inst.bind_sheet("real-b", None));
    app.initial_id = Some("real-b".to_string());

    assert!(!app.respond_draft(draft, "draft-3754", "Untitled Spreadsheet"));
    assert_eq!(app.instances["sheet-launcher"].sheet_id, "real-b");
    assert!(!app
        .card_ids("sheet-launcher")
        .iter()
        .any(|id| id.as_str() == "draft-3754"));
}

#[test]
fn failed_draft_keeps_window_usable_and_never_lists_sentinel() {
    let mut app = SheetApp::new();
    app.add_window("sheet-launcher", None, "Untitled Spreadsheet");
    let draft = app.boot("sheet-launcher", None).or_assert("draft request");
    app.fail_draft(draft);
    assert_eq!(app.instances["sheet-launcher"].sheet_id, "current");

    app.respond_list(
        0,
        vec![
            seed("current", "Ghost scratch", "2026-12-15T10:00:01Z"),
            seed("old-a", "Budget", "2026-12-15T10:00:02Z"),
        ],
    );
    assert_eq!(app.card_ids("sheet-launcher").join(","), "old-a");
    assert!(app.has_sidebar_header);
}

#[test]
fn existing_drive_workbook_does_not_ask_for_a_draft() {
    let mut app = SheetApp::new();
    app.add_window("sheet-file", None, "Budget");
    let existing = seed("real-a", "Budget", "2026-01-01T00:00:00Z");
    let draft = app.boot("sheet-file", Some(existing));
    assert!(draft.is_none(), "existing workbook does not create a draft");
    assert!(app.drafts.is_empty());
    let inst = &app.instances["sheet-file"];
    assert_eq!(inst.sheet_id, "real-a");
    assert_eq!(inst.name_input, "Budget");
}
