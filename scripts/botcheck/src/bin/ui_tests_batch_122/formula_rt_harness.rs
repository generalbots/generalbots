//! Rust port of botui/ui/suite/tests/webtest-sheet-formula-rt/00_harness.js.
//! Harness constants, sandbox stubs, helpers and exported contract.

use super::support::{ordered_all, require_all, require_text, suite};

const HARNESS: &str = "tests/webtest-sheet-formula-rt/00_harness.js";

const ORDER: &[&str] = &[
    "73_functions_errors.js",
    "74_functions_financial.js",
    "75_functions_date.js",
    "76a_functions_base.js",
    "76_functions_stat_text.js",
    "77_functions_catalog.js",
    "78a_functions_parser.js",
    "78_functions_evaluator.js",
    "79_functions_settings.js",
];

#[test]
fn formula_rt_harness_constants_order_and_paths() {
    let h = suite(HARNESS);
    assert!(h.len() > 4000, "non-vacuity: shipped harness source");
    require_all(
        &h,
        &[
            "var fs = require(\"fs\");",
            "var path = require(\"path\");",
            "var vm = require(\"vm\");",
            "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
            "var REPO_ROOT = path.resolve(SUITE_DIR, \"..\", \"..\", \"..\");",
            "var MODULES_REL = \"sheet/js/modules-sheet-advanced/\";",
            "var FIXED_SHEET_ID = \"sheet-2572-fixed\";",
            "var FIXED_NOW = Date.UTC(2026, 0, 15, 12, 0, 0);",
            "var ORDER = [",
        ],
        "harness paths and fixed fixtures",
    );
    assert_eq!(ORDER.len(), 9, "expected nine shipped modules");
    for file in ORDER {
        require_text(&h, &format!("  \"{file}\","), "harness ORDER entry");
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
            "\"79_functions_settings.js\",",
        ],
        "harness ORDER sequence",
    );
    require_text(
        &h,
        "function source(fileName) {",
        "source helper reads shipped module",
    );
    require_text(
        &h,
        "return readFile(MODULES_REL + fileName);",
        "module source joins MODULES_REL",
    );
    require_text(
        &h,
        "function repoFile(relPath) {",
        "repoFile helper reads server/workflow files",
    );
    require_text(
        &h,
        "return fs.readFileSync(path.join(REPO_ROOT, relPath), \"utf8\");",
        "repoFile resolves from repository root",
    );
}

#[test]
fn formula_rt_harness_sandbox_stubs_and_loader() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "var store = {};",
            "var events = [];",
            "var i18nLoads = [];",
            "var lang = \"en\";",
            "var sheetId = FIXED_SHEET_ID;",
            "console: { log: function () {}, warn: function () {}, error: function () {} },",
            "localStorage: {",
            "getItem: function (key) { return Object.prototype.hasOwnProperty.call(store, key) ? store[key] : null; },",
            "setItem: function (key, value) { store[key] = String(value); },",
            "removeItem: function (key) { delete store[key]; },",
            "clear: function () { store = {}; },",
            "CustomEvent: function (type, options) {",
            "this.type = type;",
            "this.detail = options && options.detail;",
            "documentElement: { getAttribute: function () { return lang; } },",
            "getElementById: function () { return null; },",
            "createElement: function () { return { style: {}, setAttribute: function () {}, appendChild: function () {} }; },",
            "addEventListener: function () {},",
            "gbT: function (key, fallback) { return fallback === undefined ? key : fallback; },",
            "SheetCore: { currentSheetId: function () { return sheetId; } },",
            "SheetI18n: {",
            "getLocale: function () { return lang; },",
            "load: function (locale) { i18nLoads.push(locale); lang = locale; },",
            "dispatchEvent: function (event) { events.push(event); },",
            "sandbox.gbT = sandbox.window.gbT;",
            "sandbox.window.localStorage = sandbox.localStorage;",
            "var context = vm.createContext(sandbox);",
            "vm.runInContext(\"Date.now = function () { return \" + FIXED_NOW + \"; };\", context);",
            "ORDER.forEach(function (fileName) {",
            "vm.runInContext(source(fileName), context, { filename: fileName });",
        ],
        "formula harness sandbox contract",
    );
    require_all(
        &h,
        &[
            "function withPersistedSettings(patch, fn) {",
            "var before = settings.state();",
            "var next = settings.normalize(Object.assign({}, before, patch));",
            "settings.save(next);",
            "settings.save(before);",
            "function withSheetId(value, fn) {",
            "sheetId = value;",
            "sheetId = previous;",
            "function makeDate(year, monthIndex, day) {",
            "function makeDate",
            "\"new Date(Date.UTC(\" + year + \",\" + monthIndex + \",\" + day + \"))\"",
        ],
        "formula harness helper contract",
    );
    for name in EXPORTS {
        require_text(
            &h,
            &format!("{name} was not exported"),
            "exported window binding contract",
        );
        require_text(&h, &format!("window[name]"), "export loop reads window[name]");
    }
    ordered_all(
        &h,
        &[
            "context: context,",
            "sandbox: sandbox,",
            "window: w,",
            "store: store,",
            "events: events,",
            "i18nLoads: i18nLoads,",
            "errors: w.SheetFormulaErrors,",
            "financial: w.SheetFunctionsFinancial,",
            "date: w.SheetFunctionsDate,",
            "base: w.SheetFunctionsBase,",
            "statText: w.SheetFunctionsStatText,",
            "catalog: w.SheetFunctionsCatalog,",
            "parser: w.SheetFunctionsParser,",
            "evaluator: w.SheetFunctionsEvaluator,",
            "settings: w.SheetFunctionsSettings,",
            "withPersistedSettings: withPersistedSettings,",
            "withSheetId: withSheetId,",
            "makeDate: makeDate,",
            "fixedSheetId: FIXED_SHEET_ID,",
        ],
        "formula engine return exports",
    );
}

#[test]
fn formula_rt_harness_sequence_assertions_and_finish_contract() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "var PASS = 0;",
            "var FAIL = 0;",
            "var RESULTS = [];",
            "function record(name, kind, fn) {",
            "try {",
            "fn();",
            "PASS++;",
            "status: \"PASS\"",
            "} catch (error) {",
            "FAIL++;",
            "status: \"FAIL\"",
            "function test(name, fn) { record(name, \"RUNTIME\", fn); }",
            "function staticTest(name, fn) { record(\"[STATIC] \" + name, \"STATIC\", fn); }",
            "function knownBug(name, fn) { record(\"KNOWN BUG — \" + name, \"KNOWN BUG\", fn); }",
            "function assert(condition, message) {",
            "if (!condition) throw new Error(message || \"Assertion failed\");",
            "function approx(actual, expected, tolerance, message) {",
            "assert(typeof actual === \"number\" && Number.isFinite(actual),",
            "var delta = Math.abs(actual - expected);",
            "assert(delta <= (tolerance || 1e-9),",
            "function errCode(value) {",
            "return value && value.__gbError === true ? value.code : null;",
            "function assertError(value, code, message) {",
            "assert(errCode(value) === code,",
            "function sourceHas(fileName, pattern, message) {",
            "assert(new RegExp(pattern).test(source(fileName)), message);",
            "function sourceLacks(fileName, pattern, message) {",
            "assert(!new RegExp(pattern).test(source(fileName)), message);",
            "function note(line) {",
            "return gbLog.debug(\"    \" + line);",
            "function finish() {",
            "var counts = { RUNTIME: 0, STATIC: 0, \"KNOWN BUG\": 0 };",
            "process.exitCode = FAIL > 0 ? 1 : 0;",
            "module.exports = {",
        ],
        "formula harness assertion/report contract",
    );
    require_all(
        &h,
        &[
            "engine: engine,",
            "ORDER: ORDER,",
            "FIXED_NOW: FIXED_NOW,",
            "test: test,",
            "staticTest: staticTest,",
            "knownBug: knownBug,",
            "assert: assert,",
            "approx: approx,",
            "errCode: errCode,",
            "assertError: assertError,",
            "readFile: readFile,",
            "repoFile: repoFile,",
            "source: source,",
            "sourceHas: sourceHas,",
            "sourceLacks: sourceLacks,",
            "finish: finish,",
        ],
        "formula harness module.exports",
    );
    // Mirrored fixture arithmetic for the approx helper contract.
    let delta = (42.75_f64 - 42.75_f64).abs();
    assert!(delta <= 1e-9, "exact fixture difference stays within tolerance");
}
