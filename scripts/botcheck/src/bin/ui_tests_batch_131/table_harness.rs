//! Rust port of botui/ui/suite/tests/webtest-slides-table/00_harness.js.
//! The JavaScript harness runs shipped modules inside a Node `vm` sandbox and
//! temporarily appends one export line for internal helpers. This port checks
//! the harness contract and performs the same single-line instrumentation on
//! the shipped sources without executing JavaScript.

use super::support::{module, require_all, suite};
use regex::Regex;

const HARNESS_JS: &str = "tests/webtest-slides-table/00_harness.js";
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
fn table_harness_sources_markers_and_single_line_instrumentation() {
    let harness = suite(HARNESS_JS);
    let model = module(MODEL_REL);
    let editor = module(EDITOR_REL);
    let bulk = module(BULK_REL);
    assert!(!model.is_empty(), "table model module is non-empty");
    assert!(!editor.is_empty(), "table editor module is non-empty");
    assert!(!bulk.is_empty(), "bulk ops module is non-empty");
    require_all(
        &harness,
        &[
            "var MODEL_REL = \"slides/modules/41_stm_table_model.js\";",
            "var EDITOR_REL = \"slides/modules/42_stm_table_editor.js\";",
            "var BULK_REL = \"slides/modules/24_bulk_ops.js\";",
            "var EDITOR_MARKER = 'if (document.readyState === \"loading\")';",
            "window.__stmEditorInternals = { finishEdit: finishEdit, cellCoords: cellCoords, ",
            "var BULK_MARKER = \"window.GBSlidesBulk = { open: open, restore: restore };\";",
            "window.__stmBulkInternals = { selected: selected, thumbFor: thumbFor, label: label, ",
            "function instrument(source, marker, exportStatement) {",
            "if (source.split(marker).length !== 2) throw new Error(\"instrumentation marker is not unique\");",
            "if (source.indexOf(exportStatement) !== -1) throw new Error(\"export already present in shipped source\");",
            "return source.replace(marker, exportStatement + \"\\n  \" + marker);",
            "function stripInstrumentation(instrumented, marker, exportStatement) {",
            "return instrumented.replace(exportStatement + \"\\n  \" + marker, marker);",
        ],
        "table harness instrumentation contract",
    );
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

#[test]
fn table_harness_fake_dom_and_loader_contracts() {
    let harness = suite(HARNESS_JS);
    require_all(
        &harness,
        &[
            "function fakeNode(attrs) {",
            "getAttribute: function (key) {",
            "setAttribute: function (key, value) { node.attrs[key] = String(value); },",
            "removeAttribute: function (key) { delete node.attrs[key]; },",
            "cloneNode: function () { return fakeNode(Object.assign({}, node.attrs)); },",
            "node._text = String(value);",
            "if (value === \"\") node.children.slice().forEach(function (child) { node.removeChild(child); });",
            "function resync() {",
            "child.nextSibling = node.children[index + 1] || null;",
            "function fakeDocument() {",
            "readyState: \"loading\",",
            "createElement: function (tag) { var node = fakeNode(); node.tag = tag; return node; },",
            "function loadTableModel() {",
            "var sandbox = { window: {}, document: {}, console: silentConsole() };",
            "vm.runInContext(source, vm.createContext(sandbox), { filename: MODEL_REL });",
            "return { stm: sandbox.window.SlidesTableMedia, source: source };",
            "function loadEditor(modelStm) {",
            "gbT: function (key, fallback) { return fallback; }",
            "instrument(source, EDITOR_MARKER, EDITOR_EXPORT)",
            "filename: EDITOR_REL + \" (single appended export; bodies verbatim)\"",
            "function loadBulkOps(outline) {",
            "instrument(source, BULK_MARKER, BULK_EXPORT)",
            "filename: BULK_REL + \" (single appended export; bodies verbatim)\"",
        ],
        "table harness fake DOM and loader contract",
    );
}

#[test]
fn table_harness_outline_host_stubs_and_exports() {
    let harness = suite(HARNESS_JS);
    require_all(
        &harness,
        &[
            "function makeOutlineHost(indices) {",
            "var thumbs = (indices || [0, 1, 2]).map(function (index) {",
            "var store = {};",
            "var statuses = [];",
            "var confirms = [];",
            "var undos = [];",
            "$$: function (selector, host) { return host && host.__checked ? host.__checked : []; },",
            "$: function (selector) { return selector === \"#sidebar-thumbs\" ? rail : null; },",
            "slides: slides,",
            "save: function (key, value) { store[key] = JSON.parse(JSON.stringify(value)); },",
            "status: function (message) { statuses.push(message); },",
            "confirm: function (config) {",
            "pushUndo: function (action) { undos.push(action); },",
            "localBadge: function () { return fakeNode(); },",
            "setConfirmResult: function (value) { confirmResult = !!value; }",
            "host.check = function (checkedIndices) {",
            "var box = fakeNode({ \"data-bulk-index\": String(index) });",
            "box.type = \"checkbox\";",
            "module.exports = {",
            "  test: test,",
            "  assert: assert,",
            "  readFile: readFile,",
            "  instrument: instrument,",
            "  stripInstrumentation: stripInstrumentation,",
            "  fakeNode: fakeNode,",
            "  fakeDocument: fakeDocument,",
            "  loadTableModel: loadTableModel,",
            "  loadEditor: loadEditor,",
            "  makeOutlineHost: makeOutlineHost,",
            "  loadBulkOps: loadBulkOps,",
            "  finish: finish,",
            "  MODEL_REL: MODEL_REL,",
            "  EDITOR_REL: EDITOR_REL,",
            "  BULK_REL: BULK_REL,",
            "  EDITOR_MARKER: EDITOR_MARKER,",
            "  EDITOR_EXPORT: EDITOR_EXPORT,",
            "  BULK_MARKER: BULK_MARKER,",
            "  BULK_EXPORT: BULK_EXPORT",
        ],
        "table harness outline host and exports",
    );
    let report_rx = match Regex::new(r"SLIDES TABLE/MEDIA — OFFLINE TEST RESULTS \(#2487\)") {
        Ok(rx) => rx,
        Err(error) => {
            assert!(false, "bad report regex: {error}");
            return;
        }
    };
    assert!(report_rx.is_match(&harness), "harness report header present");
}
