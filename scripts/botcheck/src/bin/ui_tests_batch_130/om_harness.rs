//! Rust port of `botui/ui/suite/tests/webtest-slides-om/00_harness.js`.
//! The harness is a Node vm/DOM fixture; the port pins the fixture contract and
//! the shipped module list. Runtime vm execution is a reported gap; pure model
//! assertions live in `om_core.rs` / `om_ui.rs` against `om_model.rs`.

use super::support::{ordered_all, require_all, require_text, suite};

const HARNESS: &str = "tests/webtest-slides-om/00_harness.js";

const MODULES: &[&str] = &[
    "slides/modules/46_om_state.js",
    "slides/modules/47_om_ops.js",
    "slides/modules/47_om_ops_media.js",
    "slides/modules/48_om_canvas.js",
    "slides/modules/49_om_dialog.js",
    "slides/modules/49_om_dialog_media.js",
    "slides/modules/50_om_init.js",
];

#[test]
fn om_harness_module_list_and_loader_contract() {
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
            "function test(name, fn) {",
            "function assert(condition, msg) {",
            "function equal(actual, expected, msg) {",
            "function source(rel) {",
            "function silentConsole() {",
            "function fakeNode(tag, attrs) {",
            "function dispatch(target, type, event) {",
            "function fakeDocument(canvasNode, toolbar) {",
            "function loadModules() {",
            "var ctx = vm.createContext(sandbox);",
            "MODULE_RELS.forEach(function (rel) {",
            "vm.runInContext(source(rel), ctx, { filename: rel });",
            "dispatch(doc, \"DOMContentLoaded\", {});",
        ],
        "om harness loader contract",
    );
    assert_eq!(MODULES.len(), 7, "all seven shipped modules are listed");
    ordered_all(
        &h,
        &[
            "\"slides/modules/46_om_state.js\",",
            "\"slides/modules/47_om_ops.js\",",
            "\"slides/modules/47_om_ops_media.js\",",
            "\"slides/modules/48_om_canvas.js\",",
            "\"slides/modules/49_om_dialog.js\",",
            "\"slides/modules/49_om_dialog_media.js\",",
            "\"slides/modules/50_om_init.js\"",
        ],
        "om module order",
    );
    for rel in MODULES {
        let src = suite(rel);
        require_text(&src, "\"use strict\";", "strict shipped module");
        assert!(!src.is_empty(), "shipped om module non-empty: {rel}");
    }
}

#[test]
fn om_harness_sandbox_stubs_and_clock() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "canvasNode.dataset.slideId = \"0\";",
            "var doc = fakeDocument(canvasNode, toolbar);",
            "var gbCalls = [];",
            "var store = {};",
            "getItem: function (key) {",
            "setItem: function (key, value) { store[key] = String(value); },",
            "removeItem: function (key) { delete store[key]; },",
            "clear: function () { Object.keys(store).forEach(function (key) { delete store[key]; }); }",
            "var win = makeEventTarget({",
            "__prompts: 0,",
            "alert: function () { win.__prompts++; },",
            "confirm: function () { win.__prompts++; },",
            "prompt: function () { win.__prompts++; },",
            "gbT: function (key, fallback, params) {",
            "gbCalls.push({ key: key, fallback: fallback, params: params });",
            "localStorage: storage,",
            "sessionStorage: storage,",
            "getSlidesPresentationId: function () { return \"offline-deck\"; },",
            "SlideCanvas: { canvas: canvasNode, scale: 1 }",
            "Date.now = function () { return 1700000000000; };",
            "Math.random = function () { window.__seq = (window.__seq || 0) + 1; return (window.__seq % 997) / 1001; };",
            "OM: win.GBSlidesOM,",
            "Ops: win.GBSlidesOMOps,",
            "helpers: win.GBSlidesOMOpsHelpers,",
            "Canvas: win.GBSlidesOMCanvas,",
            "Dialog: win.GBSlidesOMDialog,",
            "DialogUI: win.GBSlidesOMDialogUI,",
            "Init: win.GBSlidesObjectModel,",
        ],
        "om harness sandbox stubs",
    );
}

#[test]
fn om_harness_fake_dom_reset_report_and_exports() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "function specPart(node, part) {",
            "function matches(node, selector) {",
            "node.querySelectorAll = function (selector) {",
            "node.addEventListener = function (type, fn, capture) {",
            "node.focus = function () {",
            "node.getBoundingClientRect = function () { return { left: 0, top: 0, width: 400, height: 300 }; };",
            "function makeEventTarget(target) {",
            "function dispatch(target, type, event) {",
            "getElementById: function (id) {",
            "if (id === \"slide-canvas\") return canvasNode;",
            "if (id === \"slObjectModelBtn\") return toolbar;",
            "function reset() {",
            "e.OM.state = e.OM.fresh();",
            "e.OM.selection = [];",
            "e.OM.undoStack = [];",
            "e.OM.redoStack = [];",
            "e.OM._lastLabel = \"\";",
            "e.storage.clear();",
            "e.gbCalls.length = 0;",
            "e.document.activeElement = e.document.body;",
            "var PASS = 0;",
            "var FAIL = 0;",
            "var RESULTS = [];",
            "PASS++;",
            "FAIL++;",
            "var gbLog = globalThis.gbLog || { debug: function (line) { console.log(line); } };",
            "SLIDES OBJECT MODEL — OFFLINE TEST RESULTS (#2430)",
            "\"TOTAL: \" + (PASS + FAIL) + \" | PASS: \" + PASS + \" | FAIL: \" + FAIL",
            "process.exitCode = FAIL > 0 ? 1 : 0;",
            "function finish() {",
        ],
        "om harness runtime fixture contract",
    );
    ordered_all(
        &h,
        &[
            "module.exports = {",
            "test: test, assert: assert, equal: equal, source: source,",
            "fakeNode: fakeNode, dispatch: dispatch, fakeDocument: fakeDocument,",
            "loadModules: loadModules, env: env, reset: reset, finish: finish,",
            "MODULE_RELS: MODULE_RELS, SUITE_DIR: SUITE_DIR",
        ],
        "om harness exports",
    );
    require_text(&h, "function env() {", "lazy env singleton");
    require_text(&h, "if (!api) api = loadModules();", "env loads modules once");
    require_text(&h, "return api;", "env returns api");
}
