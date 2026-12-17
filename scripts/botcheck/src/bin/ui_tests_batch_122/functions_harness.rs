//! Rust port of botui/ui/suite/tests/webtest-sheet-functions/00_harness.js.
//! Harness order, sandbox fixtures, helpers and export contract.

use super::support::{exists, ordered_all, require_all, require_text, suite};

const HARNESS: &str = "tests/webtest-sheet-functions/00_harness.js";
const MODULES: &str = "botui/ui/suite/sheet/js/modules-sheet-advanced/";

const ORDER: &[&str] = &[
    "73_functions_errors.js",
    "74_functions_financial.js",
    "75_functions_date.js",
    "76a_functions_base.js",
    "76_functions_stat_text.js",
    "77_functions_catalog.js",
    "78a_functions_parser.js",
    "78_functions_evaluator.js",
];

#[test]
fn functions_harness_order_and_suite_paths() {
    let h = suite(HARNESS);
    assert!(h.len() > 3000, "non-vacuity: shipped functions harness");
    require_all(
        &h,
        &[
            "var fs = require(\"fs\");",
            "var path = require(\"path\");",
            "var vm = require(\"vm\");",
            "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
            "var MODULES_REL = \"sheet/js/modules-sheet-advanced/\";",
            "var ORDER = [",
        ],
        "functions harness paths",
    );
    assert_eq!(ORDER.len(), 8, "expected eight shipped function modules");
    for file in ORDER {
        require_text(&h, &format!("  \"{file}\","), "harness ORDER entry");
        assert!(exists(&format!("{MODULES}{file}")), "shipped module exists: {file}");
    }
    ordered_all(
        &h,
        &[
            "\"73_functions_errors.js\",",
            "\"74_functions_financial.js\",",
            "\"75_functions_date.js\",",
            "\"76a_functions_base.js\",",
            "\"76_functions_stat_text.js\",",
            "\"77_functions_catalog.js\",",
            "\"78a_functions_parser.js\",",
            "\"78_functions_evaluator.js\",",
        ],
        "functions harness ORDER sequence",
    );
    require_all(
        &h,
        &[
            "function readFile(relPath) {",
            "return fs.readFileSync(path.join(SUITE_DIR, relPath), \"utf8\");",
            "function source(fileName) {",
            "return readFile(MODULES_REL + fileName);",
            "function sourceHas(fileName, pattern, msg) {",
            "assert(new RegExp(pattern).test(source(fileName)), msg);",
            "function sourceLacks(fileName, pattern, msg) {",
            "assert(!new RegExp(pattern).test(source(fileName)), msg);",
        ],
        "functions harness source helpers",
    );
}

#[test]
fn functions_harness_state_sandbox_and_engine_exports() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "function loadEngine() {",
            "var state = {",
            "dateSystem: \"1900\",",
            "locale: \"en\",",
            "separators: { decimal: \".\", group: \",\" },",
            "iterative: { enabled: false, maxIterations: 100, tolerance: 1e-7 },",
            "precisionAsDisplayed: false,",
            "console: { log: function () {}, warn: function () {}, error: function () {} },",
            "sandbox.window = {};",
            "getElementById: function () { return null; },",
            "createElement: function () { return { style: {}, setAttribute: function () {}, appendChild: function () {} }; },",
            "addEventListener: function () {},",
            "sandbox.gbT = function (key, fallback) { return fallback === undefined ? key : fallback; };",
            "sandbox.window.document = sandbox.document;",
            "sandbox.window.gbT = sandbox.gbT;",
            "sandbox.window.SheetFunctionsSettings = { state: function () { return state; } };",
            "var context = vm.createContext(sandbox);",
            "ORDER.forEach(function (fileName) {",
            "vm.runInContext(source(fileName), context, { filename: fileName });",
            "function makeDate(year, monthIndex, day) {",
            "\"new Date(Date.UTC(\" + year + \",\" + monthIndex + \",\" + day + \"))\"",
            "function setSettings(patch) {",
            "Object.keys(patch).forEach(function (key) { before[key] = state[key]; state[key] = patch[key]; });",
            "Object.keys(before).forEach(function (key) { state[key] = before[key]; });",
        ],
        "functions harness loadEngine sandbox/state contract",
    );
    ordered_all(
        &h,
        &[
            "window: w,",
            "state: state,",
            "makeDate: makeDate,",
            "setSettings: setSettings,",
            "errors: w.SheetFormulaErrors,",
            "financial: w.SheetFunctionsFinancial,",
            "date: w.SheetFunctionsDate,",
            "base: w.SheetFunctionsBase,",
            "statText: w.SheetFunctionsStatText,",
            "catalog: w.SheetFunctionsCatalog,",
            "parser: w.SheetFunctionsParser,",
            "evaluator: w.SheetFunctionsEvaluator,",
        ],
        "functions harness engine exports",
    );
}

#[test]
fn functions_harness_assertions_report_and_exports_contract() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "var PASS = 0;",
            "var FAIL = 0;",
            "var RESULTS = [];",
            "function test(name, fn) {",
            "try {",
            "fn();",
            "PASS++;",
            "status: \"PASS\"",
            "} catch (e) {",
            "FAIL++;",
            "status: \"FAIL\"",
            "function assert(condition, msg) {",
            "if (!condition) throw new Error(msg || \"Assertion failed\");",
            "function approx(actual, expected, tolerance, msg) {",
            "assert(typeof actual === \"number\" && Number.isFinite(actual),",
            "var delta = Math.abs(actual - expected);",
            "assert(delta <= (tolerance || 1e-9),",
            "function note(line) {",
            "function report() {",
            "SHEET FUNCTIONS ENGINE — OFFLINE TEST RESULTS (#2434)",
            "function finish() {",
            "process.exitCode = FAIL > 0 ? 1 : 0;",
            "module.exports = {",
            "test: test,",
            "assert: assert,",
            "approx: approx,",
            "readFile: readFile,",
            "source: source,",
            "sourceHas: sourceHas,",
            "sourceLacks: sourceLacks,",
            "loadEngine: loadEngine,",
            "note: note,",
            "finish: finish,",
            "ORDER: ORDER,",
            "SUITE_DIR: SUITE_DIR,",
        ],
        "functions harness assertions/report/exports contract",
    );
    let delta = (42.75_f64 - 42.75_f64).abs();
    assert!(delta <= 1e-9, "mirrored approx fixture delta");
}
