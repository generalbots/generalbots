//! Port of `botui/ui/suite/tests/webtest-docs-nav/00_harness.js` (#2485).

use super::docs_nav_core::pad8;
use super::support::{require_match, require_text, suite};

const MODULES: [&str; 5] = [
    "docs/modules/19_nav_core.js",
    "docs/modules/20_nav_pane.js",
    "docs/modules/22_bookmarks.js",
    "docs/modules/23_quickparts.js",
    "docs/modules/24_nav_init.js",
];

#[test]
fn nav_harness_loads_exact_five_module_list_and_exports_reporting_helpers() {
    let harness = suite("tests/webtest-docs-nav/00_harness.js");
    for module in MODULES {
        require_text(&harness, &format!("\"{module}\""), "harness MODULES entry");
        assert!(!suite(module).trim().is_empty(), "{module} must not be empty");
    }
    let list = MODULES.iter().map(|module| format!("\"{module}\"")).collect::<Vec<_>>().join(r#"\s*,\s*"#);
    require_match(&harness, &list, "MODULES order");
    for needle in [
        "var dom = require(\"./01_dom\");",
        "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
        "var PASS = 0;",
        "var FAIL = 0;",
        "var RESULTS = [];",
        "function test(name, fn) {",
        "function assert(condition, msg) {",
        "function assertEqual(actual, expected, msg) {",
        "function readFile(relPath) {",
        "function deepEqual(a, b) {",
        "function SyncPromise(executor) {",
        "SyncPromise.prototype.then = function (callback) {",
        "SyncPromise.resolve = function (value) {",
        "function pad8(n) {",
        "function FixedDate() {}",
        "function fixture(options) {",
        "function article(fx, docId) {",
        "function byClass(node, cls) {",
        "function report() {",
        "DOCS NAV / QUICK PARTS OFFLINE RESULTS (#2485)",
        "process.exitCode = FAIL > 0 ? 1 : 0;",
        "module.exports = {",
        "FakeNode: dom.FakeNode,",
        "SyncPromise: SyncPromise,",
        "finish: report,",
    ] {
        require_text(&harness, needle, "nav harness contract");
    }
    require_text(&harness, "vm.runInContext(readFile(relPath), context, { filename: relPath });", "modules run in vm context");
}

#[test]
fn nav_harness_fixture_stubs_storage_crypto_clock_promise_and_fetch() {
    let harness = suite("tests/webtest-docs-nav/00_harness.js");
    for needle in [
        "gbT: function (key, fallback) { return fallback; },",
        "localStorage: {",
        "crypto: {",
        "randomUUID: function () {",
        "return pad8(uuidCounter) + \"-0000-4000-8000-000000000000\";",
        "getSelection: function () { return selection.rangeCount ? selection : null; },",
        "setTimeout: function () { return 0; },",
        "clearTimeout: function () {},",
        "function docsT(key, fallback, params) {",
        "trCalls.push({ key: key, fallback: fallback, params: params });",
        "getActiveArticle: function () { return sandbox.__article || null; },",
        "getCaretCharacterOffsetWithin: function () { return 7; },",
        "Date: FixedDate,",
        "Promise: SyncPromise,",
        "MutationObserver: function () { this.observe = function () {}; },",
        "fetch: function () { return SyncPromise.resolve({ ok: true, status: 204 }); },",
        "if (opts.noActiveArticle) delete sandbox.getActiveArticle;",
        "var context = vm.createContext(sandbox);",
        "NS: context.window.DocsNav,",
        "setArticle: function (node) { sandbox.__article = node; },",
        "addHost: function (id) {",
        "node.setAttribute(\"contenteditable\", \"true\");",
        "node.dataset.docId = docId || \"<a>\";",
        "return candidate._classes.indexOf(cls) >= 0;",
    ] {
        require_text(&harness, needle, "nav fixture contract");
    }
    require_text(&harness, "FixedDate.now = function () { return 1700000000000; };", "fixed clock");
    require_text(&harness, "FixedDate.prototype.toISOString = function () { return \"2023-11-14T22:13:20.000Z\"; };", "fixed timestamp");
    require_text(&harness, "Math: { random: function () { return 0.5; }", "fixed random");
    require_text(&harness, "selection._ranges = [{ startContainer: node, startOffset: offset }];", "caret helper");
    assert_eq!(pad8(1), "00000001");
    assert_eq!(pad8(42), "00000042");
    assert_eq!(pad8(12345678), "12345678");
}
