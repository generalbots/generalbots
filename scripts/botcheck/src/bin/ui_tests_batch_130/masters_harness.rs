//! Rust port of `botui/ui/suite/tests/webtest-slides-masters/00_harness.js`.
//! Node vm execution is replaced by source-contract pinning; runtime behaviour
//! of the pure modules is mirrored in `masters_model.rs`.

use super::support::{ordered_all, require_all, require_text, suite};

const HARNESS: &str = "tests/webtest-slides-masters/00_harness.js";

const MODULES: &[&str] = &[
    "slides/modules/60_masters_state.js",
    "slides/modules/61_masters_cascade.js",
    "slides/modules/62_masters_dialog.js",
    "slides/modules/63_masters_panels_a.js",
    "slides/modules/64_masters_panels_b.js",
    "slides/modules/64b_masters_review.js",
    "slides/modules/64c_masters_review_dom.js",
];

#[test]
fn masters_harness_modul_rels_and_vm_loader() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "\"use strict\";",
            "var fs = require(\"fs\");",
            "var path = require(\"path\");",
            "var vm = require(\"vm\");",
            "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
            "var MODULE_RELS = [",
            "function readFile(relPath) {",
            "return fs.readFileSync(path.join(SUITE_DIR, relPath), \"utf8\");",
            "function loadModules() {",
            "var context = vm.createContext(sandbox);",
            "MODULE_RELS.forEach(function (rel) {",
            "vm.runInContext(readFile(rel), context, { filename: rel });",
            "var M = sandbox.window.GBSlidesMasters;",
        ],
        "masters harness loader contract",
    );
    assert_eq!(MODULES.len(), 7, "all seven shipped modules are listed");
    ordered_all(
        &h,
        &[
            "\"slides/modules/60_masters_state.js\",",
            "\"slides/modules/61_masters_cascade.js\",",
            "\"slides/modules/62_masters_dialog.js\",",
            "\"slides/modules/63_masters_panels_a.js\",",
            "\"slides/modules/64_masters_panels_b.js\",",
            "\"slides/modules/64b_masters_review.js\",",
            "\"slides/modules/64c_masters_review_dom.js\"",
        ],
        "masters module order",
    );
    for rel in MODULES {
        let source = suite(rel);
        require_text(&source, "\"use strict\";", "strict shipped module");
        assert!(!source.is_empty(), "shipped masters module is non-empty: {rel}");
    }
}

#[test]
fn masters_harness_stubs_clock_uid_and_reset() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "function test(name, fn) {",
            "function assert(condition, msg) {",
            "if (!condition) throw new Error(msg || \"Assertion failed\");",
            "var uidSeq = 0;",
            "var store = {};",
            "getItem: function (key) {",
            "setItem: function (key, value) { store[key] = String(value); },",
            "removeItem: function (key) { delete store[key]; },",
            "clear: function () { store = {}; }",
            "function FixedDate() {}",
            "FixedDate.now = function () { return 1767225600000; };",
            "FixedDate.prototype.toISOString = function () { return \"2026-01-01T00:00:00.000Z\"; };",
            "var sandbox = {",
            "console: { log: function () {}, warn: function () {}, error: function () {} },",
            "Date: FixedDate,",
            "querySelectorAll: function () { return []; },",
            "getElementById: function () { return null; },",
            "gbT: function (key, fallback) { return fallback; },",
            "__SLIDES_PRESENTATION_ID: \"masters-offline-deck\",",
            "localStorage: storage,",
            "getSlidesPresentationId: function () { return null; }",
            "M.uid = function (prefix) { uidSeq += 1; return (prefix || \"id\") + \"_\" + uidSeq; };",
            "function resetState() {",
            "M.state = M.fresh();",
            "M.undoStack.length = 0;",
            "M.redoStack.length = 0;",
            "M.listeners = {};",
            "uidSeq = 0;",
            "storage.clear();",
        ],
        "masters harness stubs",
    );
    ordered_all(
        &h,
        &[
            "module.exports = {",
            "test: test,",
            "assert: assert,",
            "readFile: readFile,",
            "loadModules: loadModules,",
            "finish: finish,",
            "SUITE_DIR: SUITE_DIR,",
            "MODULE_RELS: MODULE_RELS",
        ],
        "masters harness exports",
    );
}

#[test]
fn masters_harness_report_and_runner_contract() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "var PASS = 0;",
            "var FAIL = 0;",
            "var RESULTS = [];",
            "PASS++;",
            "FAIL++;",
            "RESULTS.push({ name: name, status: \"PASS\" });",
            "RESULTS.push({ name: name, status: \"FAIL\", error: e.message });",
            "var gbLog = globalThis.gbLog || { debug: function (line) { console.log(line); } };",
            "function report() {",
            "var rule = \"=\".repeat(64);",
            "SLIDES MASTERS / LAYOUTS / BRAND KIT — OFFLINE TEST RESULTS",
            "\"TOTAL: \" + (PASS + FAIL) + \" | PASS: \" + PASS + \" | FAIL: \" + FAIL",
            "MODE: runtime (vm sandbox, real shipped modules 60-64c, stubbed window/document/gbT/clock/uid)",
            "STATIC source assertions for DOM-bound dialog/panel helpers (never executed)",
            "process.exitCode = FAIL > 0 ? 1 : 0;",
            "function finish() {",
            "report();",
        ],
        "masters harness report contract",
    );
}
