use super::sheet_anchored_model::SheetModel;
use super::support::{
    find_index, locale_catalog, read, require_match, require_text, LOCALES,
};

const SHEET_HTML: &str = "botui/ui/suite/sheet/sheet.html";
const SHEET_UNDO: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/04_undo.js";
const SHEET_KEYS: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/04a_undo_keys.js";
const SHEET_TABS: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/06_tabs.js";
const SHEET_VERSION: &str = "botui/ui/suite/sheet/js/constants/04b_collab_version.js";

#[test]
fn sheet_undo_refuses_other_worksheet_whichever_value_sits_there() {
    for neighbour in ["", "mine", "peer value"] {
        let mut run = SheetModel::boot("sheet-1", 0);
        run.edit_b2("mine");
        run.ws = 1;
        run.cells.clear();
        run.set_cell(1, 1, neighbour);
        assert!(!run.undo(), "undo must refuse across worksheets");
        assert_eq!(
            run.writes.len(),
            0,
            "no write reaches the transport for <{neighbour}>"
        );
        assert_eq!(
            run.cell(1, 1),
            neighbour,
            "the visible worksheet keeps its value"
        );
        assert!(
            run.can_undo(),
            "the entry stays available for its own worksheet"
        );
    }
}

#[test]
fn sheet_undo_follows_inserted_worksheet_by_anchor() {
    let mut run = SheetModel::boot("sheet-1", 0);
    run.edit_b2("mine");
    assert!(run.shift("insertSpace", 0));
    run.ws = 1;
    assert!(run.undo(), "the step is still undoable on its new index");
    assert_eq!(run.writes.len(), 1, "exactly one inverse write");
    assert_eq!(
        run.writes[0].worksheet, 1,
        "the write follows the cell, not the old index"
    );
    assert_eq!(run.writes[0].reference, "B2", "same cell reference");
}

#[test]
fn sheet_undo_for_closed_document_is_dropped_never_retargeted() {
    let mut run = SheetModel::boot("doc-A", 0);
    run.edit_b2("mine");
    run.doc = "doc-B".to_string();
    run.cells.clear();
    run.set_cell(1, 1, "mine");
    assert!(!run.undo(), "doc-B has nothing to undo");
    assert_eq!(run.writes.len(), 0, "nothing is written into the other document");
    assert_eq!(run.cell(1, 1), "mine", "doc-B keeps its value");
    assert!(
        !run.can_undo(),
        "doc-A history is not offered on doc-B"
    );
}

#[test]
fn sheet_undo_refuses_cell_overwritten_by_peer() {
    let mut run = SheetModel::boot("sheet-1", 0);
    run.edit_b2("mine");
    let anchor = match run.lookup(1, 1) {
        Some(found) => found,
        None => {
            assert!(false, "the edited cell has an anchor");
            return;
        }
    };
    run.set_cell(1, 1, "bob wins");
    run.observe_remote(anchor, "bob", 99, "bob wins");
    assert!(!run.undo(), "undo is refused while the peer wins");
    assert_eq!(run.writes.len(), 0, "no blind write reached the transport");
    assert_eq!(
        run.cell(1, 1),
        "bob wins",
        "the peer value survives"
    );
}

#[test]
fn sheet_undo_deleted_worksheet_orphans_entry() {
    let mut run = SheetModel::boot("sheet-1", 1);
    run.edit_b2("mine");
    assert!(run.shift("deleteSpace", 1));
    run.ws = 0;
    assert!(!run.undo(), "there is nothing left to revert");
    assert_eq!(
        run.writes.len(),
        0,
        "the deleted cell is not recreated on another sheet"
    );
}

#[test]
fn sheet_anchors_persist_per_document() {
    let mut run = SheetModel::boot("sheet-1", 0);
    run.edit_b2("mine");
    assert!(run.persist(), "anchors save for the open document");
    assert!(
        run.stored.contains_key("gb-undo-anchors:sheet-1"),
        "the registry is stored per document"
    );
    assert!(
        !run.stored.contains_key("gb-undo-anchors:doc-B"),
        "nothing is written for another document"
    );
}

#[test]
fn sheet_recorded_update_cell_path_is_anchored_end_to_end() {
    let mut run = SheetModel::boot("sheet-1", 0);
    run.record_api_update("B2", "typed by alice");
    run.set_cell(1, 1, "typed by alice");
    assert!(run.can_undo(), "the edit became an undo step");
    assert!(
        run.lookup(1, 1).is_some(),
        "the step's cell is anchored"
    );
    run.ws = 1;
    run.cells.clear();
    run.set_cell(1, 1, "bob on sheet 2");
    let before = run.writes.len();
    assert!(
        !run.undo(),
        "the inverse is refused on the visible sheet"
    );
    assert_eq!(
        run.writes.len(),
        before,
        "the editor's own write is the last one sent"
    );
    assert_eq!(
        run.cell(1, 1),
        "bob on sheet 2",
        "the peer's cell on the visible sheet is untouched"
    );
}

#[test]
fn sheet_static_module_order_and_contracts() {
    let html = read(SHEET_HTML);
    let anchors_at = find_index(
        &html,
        "/suite/sheet/js/modules-sheet-advanced/04_undo_anchors.js",
        "anchor module loaded",
    );
    let undo_at = find_index(
        &html,
        "/suite/sheet/js/modules-sheet-advanced/04_undo.js",
        "history module loaded",
    );
    assert!(
        anchors_at < undo_at,
        "anchors load before the module that consumes them"
    );
    let source = read(SHEET_UNDO);
    require_text(
        &source,
        "window.SheetAnchors.adapters",
        "adapters resolve anchor -> cell",
    );
    require_text(&source, "cellAnchors(newSnap)", "every entry stamps its cells");
    require_text(
        &source,
        "key: anchor === undefined ? key : anchor,",
        "engine key is anchor not position",
    );
    require_text(
        &source,
        "function blockedReason(entry)",
        "foreign cells are detected",
    );
    require_text(
        &source,
        "function bindDocument()",
        "history is scoped to the open document",
    );
    require_text(
        &read(SHEET_VERSION),
        "window.SheetAnchors.lookup(key)",
        "applyRemote translates position to cell anchor",
    );
    require_text(
        &read(SHEET_TABS),
        "anchors.shift(kind, index)",
        "worksheet add/delete shifts registry through sheet module",
    );
    require_text(
        &read(SHEET_KEYS),
        "function wrapUpdateCell()",
        "edit recorder lives with other entry points",
    );
}

#[test]
fn sheet_locales_explain_cross_worksheet_and_deleted_cell_refusals() {
    for locale in LOCALES {
        let catalog = locale_catalog(locale, "ui-apps-runtime.ftl");
        for key in ["collab-undo-other-worksheet", "collab-undo-cell-gone"] {
            require_match(
                &catalog,
                &format!(r"(?m)^{key}\s*=\s*\S"),
                &format!("{locale} must define {key}"),
            );
        }
    }
}
