//! Product source marker and instrumentation checks carried over from the
//! retired JavaScript table harness. The deleted harness temporarily appended
//! one export line for internal helpers; this port performs the same
//! single-line instrumentation on the shipped sources without executing JS.

use super::support::module;

const MODEL_REL: &str = "41_stm_table_model.js";
const EDITOR_REL: &str = "42_stm_table_editor.js";
const BULK_REL: &str = "24_bulk_ops.js";

const EDITOR_MARKER: &str = "if (document.readyState === \"loading\")";
const EDITOR_EXPORT: &str = "window.__stmEditorInternals = { finishEdit: finishEdit, cellCoords: cellCoords, currentCellModel: currentCellModel, selectCell: selectCell, applyMutation: applyMutation };";
const BULK_MARKER: &str = "window.GBSlidesBulk = { open: open, restore: restore };";
const BULK_EXPORT: &str = "window.__stmBulkInternals = { selected: selected, thumbFor: thumbFor, label: label, snapshot: snapshot, restoreOrder: restoreOrder, move: move, duplicate: duplicate, remove: remove, hide: hide, renderRows: renderRows };";

fn instrument(source: &str, marker: &str, export_statement: &str) -> String {
    if source.matches(marker).count() != 1 {
        assert!(false, "instrumentation marker is not unique");
    }
    if source.contains(export_statement) {
        assert!(false, "export already present in shipped source");
    }
    source.replacen(marker, &format!("{export_statement}\n  {marker}"), 1)
}

fn strip_instrumentation(instrumented: &str, marker: &str, export_statement: &str) -> String {
    instrumented.replacen(&format!("{export_statement}\n  {marker}"), marker, 1)
}

#[test]
fn table_sources_markers_and_single_line_instrumentation() {
    let model = module(MODEL_REL);
    let editor = module(EDITOR_REL);
    let bulk = module(BULK_REL);
    assert!(!model.is_empty(), "table model module is non-empty");
    assert!(!editor.is_empty(), "table editor module is non-empty");
    assert!(!bulk.is_empty(), "bulk ops module is non-empty");
    assert_eq!(editor.matches(EDITOR_MARKER).count(), 1, "editor marker unique");
    assert!(!editor.contains(EDITOR_EXPORT), "editor export absent before instrumentation");
    assert_eq!(bulk.matches(BULK_MARKER).count(), 1, "bulk marker unique");
    assert!(!bulk.contains(BULK_EXPORT), "bulk export absent before instrumentation");
    let editor_instrumented = instrument(&editor, EDITOR_MARKER, EDITOR_EXPORT);
    assert_eq!(editor_instrumented.matches(EDITOR_EXPORT).count(), 1);
    assert_eq!(
        strip_instrumentation(&editor_instrumented, EDITOR_MARKER, EDITOR_EXPORT),
        editor,
        "editor source altered beyond the appended export"
    );
    let bulk_instrumented = instrument(&bulk, BULK_MARKER, BULK_EXPORT);
    assert_eq!(bulk_instrumented.matches(BULK_EXPORT).count(), 1);
    assert_eq!(
        strip_instrumentation(&bulk_instrumented, BULK_MARKER, BULK_EXPORT),
        bulk,
        "bulk source altered beyond the appended export"
    );
}
