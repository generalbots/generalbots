//! Rust port of botui/ui/suite/tests/webtest-sheet-reporting/00_harness.js.
//! VM/DOM harness behaviour is pinned to static source contracts; pure helper
//! arithmetic (gbT interpolation) is mirrored in Rust.

use super::support::{ordered_all, require_all, require_text, suite};

const HARNESS: &str = "tests/webtest-sheet-reporting/00_harness.js";

const SOURCES: &[(&str, &str)] = &[
    ("core", "53_reporting_core.js"),
    ("print", "54_reporting_print.js"),
    ("preview", "55_reporting_preview.js"),
    ("dashboard", "56_reporting_dashboard.js"),
    ("schedule", "57_reporting_schedule.js"),
    ("boot", "58_reporting_boot.js"),
];

fn gb_t(key: &str, fallback: Option<&str>, params: &[(&str, &str)]) -> String {
    let mut out = match fallback {
        Some(text) => text.to_string(),
        None => key.to_string(),
    };
    for (name, value) in params {
        let braced = format!("{{{name}}}");
        out = out.replace(&braced, value);
    }
    out
}

#[test]
fn reporting_harness_paths_and_module_table() {
    let h = suite(HARNESS);
    assert!(h.len() > 4000, "non-vacuity: shipped harness source");
    require_all(
        &h,
        &[
            "var fs = require(\"fs\");",
            "var path = require(\"path\");",
            "var vm = require(\"vm\");",
            "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
            "var MODULE_DIR = \"sheet/js/modules-sheet-advanced/\";",
            "var SOURCES = {",
        ],
        "reporting harness paths",
    );
    ordered_all(
        &h,
        &[
            "core: MODULE_DIR + \"53_reporting_core.js\",",
            "print: MODULE_DIR + \"54_reporting_print.js\",",
            "preview: MODULE_DIR + \"55_reporting_preview.js\",",
            "dashboard: MODULE_DIR + \"56_reporting_dashboard.js\",",
            "schedule: MODULE_DIR + \"57_reporting_schedule.js\",",
            "boot: MODULE_DIR + \"58_reporting_boot.js\",",
        ],
        "reporting harness SOURCES order",
    );
    ordered_all(
        &h,
        &[
            "var PASS = 0;",
            "var FAIL = 0;",
            "var RESULTS = [];",
            "function test(name, fn) {",
            "function assert(condition, message) {",
            "if (!condition) throw new Error(message || \"Assertion failed\");",
            "function equal(actual, expected, message) {",
            "assert(actual === expected,",
            "function deep(actual, expected, message) {",
            "var left = JSON.stringify(actual);",
            "var right = JSON.stringify(expected);",
            "assert(left === right,",
            "function readFile(relPath) {",
            "return fs.readFileSync(path.join(SUITE_DIR, relPath), \"utf8\");",
            "var gbLog = globalThis.gbLog || { debug: function (line) { console.log(line); } };",
            "function finish() {",
            "gbLog.debug(\"SHEET REPORTING — OFFLINE TEST RESULTS (#2438)\");",
            "gbLog.debug(\"TOTAL: \" + (PASS + FAIL) + \" | PASS: \" + PASS + \" | FAIL: \" + FAIL);",
            "process.exitCode = FAIL > 0 ? 1 : 0;",
            "module.exports = {",
        ],
        "reporting harness runner contract",
    );
    assert_eq!(SOURCES.len(), 6, "expected six shipped reporting modules");
    for (key, file) in SOURCES {
        require_text(&h, &format!("{key}: MODULE_DIR + \"{file}\","), "SOURCES mapping");
        let module = suite(&format!("sheet/js/modules-sheet-advanced/{file}"));
        assert!(!module.is_empty(), "shipped reporting module is non-empty: {file}");
        require_text(&module, "window.SheetReporting", "shipped reporting module exports window binding");
    }
    require_text(&h, "SOURCES: SOURCES,", "harness exports SOURCES");
    require_text(&h, "SUITE_DIR: SUITE_DIR,", "harness exports SUITE_DIR");
    require_text(&h, "test: test,", "harness exports test");
    require_text(&h, "readFile: readFile,", "harness exports readFile");
    require_text(&h, "loadModules: loadModules,", "harness exports loadModules");
    require_text(&h, "finish: finish,", "harness exports finish");
}

#[test]
fn reporting_harness_storage_dom_and_i18n_stubs() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "function makeStorage() {",
            "var map = new Map();",
            "return map.has(String(key)) ? String(map.get(String(key))) : null;",
            "function makeDom() {",
            "function register(node) {",
            "function liveNodes() {",
            "function querySelectorAll(selector) {",
            "if (selector === \"[data-i18n]\") {",
            "if (selector === \"[data-i18n-placeholder]\") {",
            "if (selector.indexOf(\"button:not\") >= 0) {",
            "/^(BUTTON|INPUT|SELECT)$/.test(node.tagName) && !node.disabled",
            "function querySelector(selector) {",
            "function makeNode(tag) {",
            "setAttribute: function (name, value) { node.attributes[name] = String(value); },",
            "appendChild: function (child) { node.children.push(child); return child; },",
            "dispatch: function (name, event) {",
            "focus: function () { node.focusCount++; doc.activeElement = node; },",
            "doc.body = makeNode(\"body\");",
            "doc.activeElement = makeNode(\"button\");",
        ],
        "reporting harness DOM stub contract",
    );
    require_all(
        &h,
        &[
            "function gbT(key, fallback, params) {",
            "var out = fallback == null ? String(key) : String(fallback);",
            "out = out.split(\"{\" + name + \"}\").join(String(params[name]));",
            "function loadModules() {",
            "var dom = makeDom();",
            "var storage = makeStorage();",
            "var sandbox = {",
            "window: win,",
            "document: dom.document,",
            "localStorage: storage,",
            "console: { log: function () {}, warn: function () {}, error: function () {} },",
            "sandbox.gbT = gbT;",
            "win.gbT = gbT;",
            "win.localStorage = storage;",
            "win.SheetCore = {",
            "currentSheetId: function () { return \"sheet-A\"; },",
            "currentSheetName: function () { return \"Budget\"; },",
            "win.__LOADED_SHEET = { id: \"sheet-A\", name: \"Budget\" };",
            "var context = vm.createContext(sandbox);",
            "vm.runInContext(readFile(SOURCES[key]), context, { filename: SOURCES[key] });",
        ],
        "reporting harness sandbox contract",
    );
    ordered_all(
        &h,
        &[
            "core: win.SheetReportingCore,",
            "print: win.SheetReportingPrint,",
            "preview: win.SheetReportingPreview,",
            "dashboard: win.SheetReportingDashboard,",
            "schedule: win.SheetReportingSchedule,",
            "boot: win.SheetReporting,",
            "resetState: function () { storage.clear(); },",
            "makeDate: win.__makeDate,",
            "withFixedIds: function (fn) {",
        ],
        "reporting harness return exports",
    );
    require_text(&h, "Math.random = function () { return 0.5; };", "fixed random stub");
    require_text(
        &h,
        "Date.now = function () { return 1767225600000; };",
        "fixed clock stub",
    );
    require_text(
        &h,
        "return new Date(y, m, d, h == null ? 0 : h, min == null ? 0 : min);",
        "makeDate helper contract",
    );
    require_text(&h, "window.__gbOrigRandom = Math.random;", "random saved before override");
    require_text(&h, "window.__gbOrigNow = Date.now;", "clock saved before override");
    assert_eq!(
        gb_t("sheet-rpt-area-summary", None, &[("count", "3")]),
        "sheet-rpt-area-summary"
    );
    assert_eq!(
        gb_t("sheet-rpt-field-page", Some("Page {page} of {total}"), &[("page", "2"), ("total", "5")]),
        "Page 2 of 5"
    );
}
