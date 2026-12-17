use super::support::{ordered_all, require_all, suite};

const HARNESS: &str = "tests/webtest-slides-insert/00_harness.js";
const MODULES: &[&str] = &[
    "slides/modules/10_insert_catalog.js",
    "slides/modules/11_insert_dialog.js",
    "slides/modules/11a_insert_reuse.js",
    "slides/modules/11b_insert_fields.js",
    "slides/modules/12_insert_actions.js",
    "slides/modules/13_insert_place.js",
];

fn gb_t_stub(key: &str, params: &[(&str, &str)]) -> String {
    let mut out = format!("<{key}>");
    for (name, value) in params {
        out = out.replace(&format!("{{{name}}}"), value);
    }
    out
}

#[test]
fn insert_harness_module_order_and_sandbox_stubs() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "var fs = require(\"fs\");",
            "var path = require(\"path\");",
            "var vm = require(\"vm\");",
            "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
            "var REPO_DIR = path.resolve(SUITE_DIR, \"..\", \"..\", \"..\");",
            "var MODULE_RELS = [",
            "function loadModules() {",
            "var context = vm.createContext(sandbox);",
            "MODULE_RELS.forEach(function (rel) {",
            "vm.runInContext(readSuite(rel), context, { filename: rel });",
            "sandbox.SlidesInsertPlace.newId = function () { uid += 1; return \"<uid\" + uid + \">\"; };",
            "function reset() {",
            "var env = loadModules();",
        ],
        "insert harness loader contract",
    );
    assert_eq!(MODULES.len(), 6, "harness loads six shipped insert modules");
    for file in MODULES {
        require_text(&h, &format!("  \"{file}\","), "harness MODULE_RELS entry");
    }
    ordered_all(
        &h,
        &[
            "\"slides/modules/10_insert_catalog.js\",",
            "\"slides/modules/11_insert_dialog.js\",",
            "\"slides/modules/11a_insert_reuse.js\",",
            "\"slides/modules/11b_insert_fields.js\",",
            "\"slides/modules/12_insert_actions.js\",",
            "\"slides/modules/13_insert_place.js\",",
        ],
        "insert harness module order",
    );
    for file in MODULES {
        let source = suite(*file);
        assert!(!source.is_empty(), "shipped insert module is non-empty: {file}");
        require_text(&source, "\"use strict\";", "strict shipped module");
    }
}

#[test]
fn insert_harness_dom_helpers_and_exports_contract() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "function record(name, status, error) {",
            "function test(name, fn) {",
            "function asyncTest(name, fn) {",
            "function assert(condition, msg) {",
            "function readRepo(rel) {",
            "function readSuite(rel) {",
            "function dataName(key) {",
            "function splitParts(selector) {",
            "function matchesCompound(node, compound) {",
            "function queryAll(root, selector) {",
            "function dispatch(node, type, event) {",
            "function fakeNode(tag) {",
            "function fakeDocument() {",
            "function memoryStorage() {",
            "getAttribute: function (name) {",
            "setAttribute: function (name, value) { node.attrs[name] = String(value); },",
            "querySelector: function (selector) { return queryAll(node, selector)[0] || null; },",
            "createElement: function (tag) { return fakeNode(tag); },",
            "createElementNS: function (_ns, tag) { return fakeNode(tag); },",
        ],
        "insert harness helper surface",
    );
    require_all(
        &h,
        &[
            "sandbox.SlidesInsertPlace.newId = function () { uid += 1; return \"<uid\" + uid + \">\"; };",
            "sandbox.SlidesInsertHub.close();",
            "win.localStorage.clear();",
            "win.sessionStorage.clear();",
            "sandbox.SlidesInsertHub.category = \"recent\";",
            "sandbox.SlidesInsertHub.query = \"\";",
            "sandbox.SlidesInsertHub.selectedId = null;",
            "sandbox.SlidesInsertHub.reuseItems = [];",
            "sandbox.SlidesInsertHub.optionCache = null;",
            "sandbox.SlidesInsertPlace._cascade = 0;",
            "sandbox.SlidesInsertPlace.pendingImages = {};",
            "win.SlideCanvas.scale = 1;",
            "fetchCalls.length = 0;",
            "refreshCalls.length = 0;",
            "toasts.length = 0;",
            "uid = 0;",
        ],
        "insert harness reset contract",
    );
}

#[test]
fn insert_harness_report_gbt_and_exports() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "var gbLog = globalThis.gbLog || { debug: function (line) { console.log(line); } };",
            "function report() {",
            "SLIDES INSERT HUB — OFFLINE TEST RESULTS (#2428)",
            "function mark(name, status, error) {",
            "function finish() {",
            "process.exitCode = FAIL > 0 ? 1 : 0;",
            "module.exports = {",
            "test: test,",
            "asyncTest: asyncTest,",
            "assert: assert,",
            "readRepo: readRepo,",
            "readSuite: readSuite,",
            "env: env,",
            "MODULE_RELS: MODULE_RELS,",
            "SUITE_DIR: SUITE_DIR,",
            "REPO_DIR: REPO_DIR,",
            "text: text,",
            "setText: setText,",
            "fire: fire,",
            "queryAll: queryAll,",
            "finish: finish,",
        ],
        "insert harness report and exports",
    );
    require_all(
        &h,
        &[
            "function gbT(key, fallback, params) {",
            "var out = \"<\" + key + \">\";",
            "out = out.split(\"{\" + name + \"}\").join(String(params[name]));",
            "gbT: gbT,",
        ],
        "insert harness gbT stub",
    );
    assert_eq!(
        gb_t_stub("slides-insert-status-selected", &[("name", "Two columns")]),
        "<slides-insert-status-selected>"
    );
    assert_eq!(gb_t_stub("Step {n}", &[("n", "1")]), "<Step 1>");
    assert_eq!(
        gb_t_stub("slides-insert-status-failed", &[("error", "HTTP 503")]),
        "<slides-insert-status-failed>"
    );
}
