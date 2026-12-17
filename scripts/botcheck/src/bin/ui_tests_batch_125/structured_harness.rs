//! Rust port of botui/ui/suite/tests/webtest-sheet-structured/00_harness.js.
//! VM/DOM harness behaviour is pinned to static source contracts.

use super::support::{ordered_all, require_all, require_text, suite};

const HARNESS: &str = "tests/webtest-sheet-structured/00_harness.js";

const MODULE_RELS: &[&str] = &[
    "sheet/js/modules-sheet-advanced/37a_structured_geometry.js",
    "sheet/js/modules-sheet-advanced/38_structured_core.js",
    "sheet/js/modules-sheet-advanced/38a_structured_commit.js",
    "sheet/js/modules-sheet-advanced/39_structured_sparklines.js",
    "sheet/js/modules-sheet-advanced/40_structured_slicer.js",
    "sheet/js/modules-sheet-advanced/41a_structured_goalseek_solver.js",
    "sheet/js/modules-sheet-advanced/41_structured_goalseek.js",
    "sheet/js/modules-sheet-advanced/42_structured_scenarios.js",
];

#[test]
fn structured_harness_module_table_and_paths() {
    let h = suite(HARNESS);
    assert!(h.len() > 4000, "non-vacuity: shipped harness source");
    require_all(
        &h,
        &[
            "var fs = require(\"fs\");",
            "var path = require(\"path\");",
            "var vm = require(\"vm\");",
            "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
            "var CORE_REL = \"sheet/js/modules-sheet-advanced/38_structured_core.js\";",
            "var MODULE_RELS = [",
            "  CORE_REL,",
            "];",
        ],
        "structured harness paths",
    );
    assert_eq!(MODULE_RELS.len(), 8, "expected eight shipped structured modules");
    ordered_all(
        &h,
        &[
            "\"sheet/js/modules-sheet-advanced/37a_structured_geometry.js\",",
            "CORE_REL,",
            "\"sheet/js/modules-sheet-advanced/38a_structured_commit.js\",",
            "\"sheet/js/modules-sheet-advanced/39_structured_sparklines.js\",",
            "\"sheet/js/modules-sheet-advanced/40_structured_slicer.js\",",
            "\"sheet/js/modules-sheet-advanced/41a_structured_goalseek_solver.js\",",
            "\"sheet/js/modules-sheet-advanced/41_structured_goalseek.js\",",
            "\"sheet/js/modules-sheet-advanced/42_structured_scenarios.js\",",
        ],
        "structured harness MODULE_RELS order",
    );
    let expected_exports: &[(&str, &str)] = &[
        ("37a_structured_geometry.js", "SheetStructuredGeometry"),
        ("38_structured_core.js", "SheetStructured"),
        ("38a_structured_commit.js", "SheetStructuredCommit"),
        ("39_structured_sparklines.js", "SheetStructuredSparklines"),
        ("40_structured_slicer.js", "SheetStructuredSlicer"),
        ("41a_structured_goalseek_solver.js", "SheetStructuredGoalSeekSolver"),
        ("41_structured_goalseek.js", "SheetStructuredGoalSeek"),
        ("42_structured_scenarios.js", "SheetStructuredScenarios"),
    ];
    assert_eq!(expected_exports.len(), MODULE_RELS.len(), "every module has an export binding");
    for (rel, export) in expected_exports {
        let full = format!("sheet/js/modules-sheet-advanced/{rel}");
        assert!(MODULE_RELS.iter().any(|item| **item == full), "harness order lists {rel}");
        let module = suite(&full);
        require_text(&module, &format!("window.{export} ="), "module exports window binding");
    }
    require_text(&h, "CORE_REL: CORE_REL,", "harness exports CORE_REL");
    require_text(&h, "MODULE_RELS: MODULE_RELS,", "harness exports MODULE_RELS");
    require_text(&h, "SUITE_DIR: SUITE_DIR,", "harness exports SUITE_DIR");
}

#[test]
fn structured_harness_element_storage_and_sandbox_contract() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "function makeStorage() {",
            "var data = Object.create(null);",
            "function makeElement(tag) {",
            "tagName: String(tag || \"\").toUpperCase(),",
            "setAttribute: function (name, value) { this.attributes[name] = String(value); },",
            "getAttribute: function (name) {",
            "removeAttribute: function (name) { delete this.attributes[name]; },",
            "appendChild: function (child) {",
            "child.parentNode = this;",
            "child.isConnected = true;",
            "removeChild: function (child) {",
            "remove: function () {",
            "contains: function (other) {",
            "function fire(node, type, extra) {",
            "var event = {",
            "function findAll(root, predicate) {",
            "doc.body = makeElement(\"body\");",
            "doc.body.isConnected = true;",
            "doc.activeElement = null;",
            "doc.createElement = makeElement;",
            "function loadModules() {",
            "var local = makeStorage();",
            "var session = makeStorage();",
            "var sandbox = {",
            "console: { warn: function () {}, error: function () {}, log: function () {} },",
            "document: doc,",
            "localStorage: local,",
            "sessionStorage: session,",
            "gbT: function (key, fallback) { return fallback; },",
            "var context = vm.createContext(sandbox);",
            "sandbox.window = sandbox;",
            "sandbox.sheetNotify = null;",
            "sandbox.SheetUndo = null;",
            "MODULE_RELS.forEach(function (rel) {",
            "vm.runInContext(readFile(rel), context, { filename: rel });",
        ],
        "structured harness element/sandbox contract",
    );
    ordered_all(
        &h,
        &[
            "window: sandbox,",
            "context: context,",
            "document: doc,",
            "localStorage: local,",
            "sessionStorage: session,",
            "S: sandbox.SheetStructured,",
            "Spark: sandbox.SheetStructuredSparklines,",
            "Slicer: sandbox.SheetStructuredSlicer,",
            "Goal: sandbox.SheetStructuredGoalSeek,",
            "Scenarios: sandbox.SheetStructuredScenarios,",
        ],
        "structured harness loadModules return contract",
    );
    require_all(
        &h,
        &[
            "function newCellMap(env) {",
            "return vm.runInContext(\"new Map()\", env.context);",
            "function setCell(env, ref, data) {",
            "if (!pos) throw new Error(\"bad fixture ref: \" + ref);",
            "env.window.SheetVirtualGrid.cells.set(pos.row + \",\" + pos.col, data);",
            "function attachGrid(env) {",
            "env.window.SheetVirtualGrid = { cells: newCellMap(env) };",
            "function report() {",
            "gbLog.debug(\"SHEET STRUCTURED DATA / WHAT-IF — OFFLINE TEST RESULTS\");",
            "process.exitCode = FAIL > 0 ? 1 : 0;",
            "function finish() {",
            "report();",
            "module.exports = {",
        ],
        "structured harness cell helper/report contract",
    );
    for name in [
        "test: test,",
        "assert: assert,",
        "readFile: readFile,",
        "loadModules: loadModules,",
        "attachGrid: attachGrid,",
        "setCell: setCell,",
        "newCellMap: newCellMap,",
        "findAll: findAll,",
        "fire: fire,",
        "finish: finish,",
    ] {
        require_text(&h, name, "structured harness export");
    }
}
