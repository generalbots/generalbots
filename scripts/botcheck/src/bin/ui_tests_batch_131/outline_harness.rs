//! Rust port of botui/ui/suite/tests/webtest-slides-outline/00_harness.js.
//! The JavaScript file is the shared Node `vm` harness for the outline suite.
//! Rust cannot run that sandbox, so this port pins the harness manifest, its
//! sandbox stubs, fixture helpers and namespace bindings; runtime DOM
//! execution remains a reported gap.

use super::support::{count_matches, exists, find_index, module, require_all, suite};

const HARNESS_JS: &str = "tests/webtest-slides-outline/00_harness.js";

const MODULES: &[&str] = &[
    "20_outline_shared.js",
    "21_outline_view.js",
    "22_find_replace.js",
    "23_sections.js",
    "25_notes_workspace.js",
    "26_accessibility.js",
    "27_deck_properties.js",
    "28_outline_init.js",
];

#[test]
fn outline_harness_loads_eight_shipped_modules_in_order() {
    let harness = suite(HARNESS_JS);
    require_all(
        &harness,
        &[
            "\"use strict\";",
            "var fs = require(\"fs\");",
            "var path = require(\"path\");",
            "var vm = require(\"vm\");",
            "var dom = require(\"./00_dom\");",
            "var MODULES = [",
            "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
            "MODULES.forEach(function (rel) {",
            "vm.runInContext(readFile(rel), CONTEXT, { filename: rel });",
        ],
        "outline harness source contract",
    );
    for name in MODULES {
        let rel = format!("slides/modules/{name}");
        require_all(
            &harness,
            &[&format!("\"{rel}\",")],
            "outline harness module manifest",
        );
        assert!(exists(&format!("botui/ui/suite/{rel}")), "module exists: {rel}");
        assert!(!module(name).is_empty(), "module is non-empty: {name}");
    }
    assert_eq!(
        count_matches(&harness, "\"slides/modules/"),
        MODULES.len(),
        "harness lists exactly eight modules"
    );
    let first = find_index(&harness, "\"slides/modules/20_outline_shared.js\"", "first module");
    let last = find_index(&harness, "\"slides/modules/28_outline_init.js\"", "last module");
    assert!(first < last, "module manifest order is stable");
}

#[test]
fn outline_harness_sandbox_stubs_and_fixture_helpers() {
    let harness = suite(HARNESS_JS);
    require_all(
        &harness,
        &[
            "gbT: function (key, fallback, params) {",
            "String(fallback == null ? key : fallback)",
            "text.replace(/\\{(\\w+)\\}/g",
            "localStorage: {",
            "getItem: function (key)",
            "setItem: function (key, value)",
            "removeItem: function (key)",
            "clear: function ()",
            "setTimeout: function (fn, ms) { TIMERS.push({ fn: fn, ms: ms }); return TIMERS.length; }",
            "clearTimeout: noop,",
            "getSlidesPresentationId: function () { return \"deck-A\"; },",
            "getComputedStyle: function (el)",
            "refreshSlideView: function (index) { WIN.__jumps.push(index); },",
            "__jumps: [],",
            "__ajax: [],",
            "htmx: {",
            "ajax: function (method, url, options) { WIN.__ajax.push([method, url, options]); }",
            "var CONTEXT = vm.createContext({",
            "Date: { now: function () { return CLOCK; } }",
        ],
        "outline harness sandbox stubs",
    );
    require_all(
        &harness,
        &[
            "function fixture() {",
            "DOC.body.textContent = \"\";",
            "WIN.__jumps.length = 0;",
            "WIN.__ajax.length = 0;",
            "app.id = \"slides-app\";",
            "DOC.activeElement = null;",
            "function stackState() {",
            "undo.className = \"slides-tools-undo\";",
            "redo.className = \"slides-tools-redo\";",
            "WIN.GBSlidesOutline.updateUndoUI();",
            "function resetUndo() {",
            "while (!stackState().undo && guard++ < 200) WIN.GBSlidesOutline.undo();",
            "function flushTimers() {",
            "var pending = TIMERS.splice(0, TIMERS.length);",
            "function byKey(key) {",
            "all[i].getAttribute(\"data-i18n\") === key",
            "function gbLog(line) {",
            "process.exitCode = FAIL > 0 ? 1 : 0;",
        ],
        "outline harness fixture helpers",
    );
    require_all(
        &harness,
        &[
            "module.exports = {",
            "  test: test, assert: assert, equal: equal, readFile: readFile,",
            "  finish: report, MODULES: MODULES, SUITE_DIR: SUITE_DIR, CONTEXT: CONTEXT,",
            "  O: WIN.GBSlidesOutline,",
            "  V: WIN.GBSlidesOutlineView,",
            "  F: WIN.GBSlidesFindReplace,",
            "  S: WIN.GBSlidesSections,",
            "  N: WIN.GBSlidesNotes,",
            "  A: WIN.GBSlidesAccessibility,",
            "  P: WIN.GBSlidesProperties,",
            "  R: WIN.GBSlidesReview,",
            "  fixture: fixture, resetUndo: resetUndo, stackState: stackState,",
            "  flushTimers: flushTimers, byKey: byKey,",
            "  clearStorage: function () { STORAGE.clear(); },",
            "  setClock: function (value) { CLOCK = value; },",
            "  storageKeys: function () { return Array.from(STORAGE.keys()); }",
        ],
        "outline harness exports",
    );
}
