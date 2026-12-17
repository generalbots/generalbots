//! Rust port of botui/ui/suite/tests/webtest-slides-chart/00_harness.js.
//! Module order, sandbox stubs and exported contract are pinned to source.

use super::support::{ordered_all, require_all, require_text, suite};

const HARNESS: &str = "tests/webtest-slides-chart/00_harness.js";
const MODULES: &[&str] = &[
    "slides/modules/75_charts_state.js",
    "slides/modules/76_charts_style.js",
    "slides/modules/80_charts_linking.js",
];

pub fn module(name: &str) -> String {
    suite(name)
}

#[test]
fn chart_harness_module_order_and_loader() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "var fs = require(\"fs\");",
            "var path = require(\"path\");",
            "var vm = require(\"vm\");",
            "var SUITE_DIR = path.resolve(__dirname, \"..\", \"..\");",
            "var MODULE_RELS = [",
            "function loadCharts() {",
            "var memory = {};",
            "var sandbox = {",
            "document: {},",
            "gbT: function (key, fallback) { return fallback; },",
            "localStorage: {",
            "getItem: function (key) {",
            "setItem: function (key, value) { memory[key] = String(value); },",
            "removeItem: function (key) { delete memory[key]; },",
            "var context = vm.createContext(sandbox);",
            "MODULE_RELS.forEach(function (rel) {",
            "vm.runInContext(readFile(rel), context, { filename: rel });",
            "return { C: sandbox.window.GBSlidesCharts, sandbox: sandbox, memory: memory };",
            "var loaded = loadCharts();",
            "var C = loaded.C;",
        ],
        "chart harness loader contract",
    );
    assert_eq!(MODULES.len(), 3, "chart harness loads three shipped modules");
    for file in MODULES {
        require_text(&h, &format!("  \"{file}\","), "harness MODULE_RELS entry");
    }
    ordered_all(
        &h,
        &[
            "\"slides/modules/75_charts_state.js\",",
            "\"slides/modules/76_charts_style.js\",",
            "\"slides/modules/80_charts_linking.js\",",
        ],
        "chart module load order",
    );
    for file in MODULES {
        let source = module(file);
        require_text(&source, "\"use strict\";", "strict shipped module");
        assert!(!source.is_empty(), "shipped chart module is non-empty: {file}");
    }
    let state = module(MODULES[0]);
    require_text(&state, "window.GBSlidesCharts = window.GBSlidesCharts || {}", "state namespace");
    let style = module(MODULES[1]);
    require_text(&style, "var S = (C.style = C.style || {});", "style surface");
    let link = module(MODULES[2]);
    require_text(&link, "var L = (C.link = C.link || {});", "link surface");
}

#[test]
fn chart_harness_reset_report_and_exports() {
    let h = suite(HARNESS);
    require_all(
        &h,
        &[
            "var PASS = 0;",
            "var FAIL = 0;",
            "var RESULTS = [];",
            "function test(name, fn) {",
            "fn();",
            "PASS++;",
            "status: \"PASS\"",
            "FAIL++;",
            "status: \"FAIL\"",
            "function assert(condition, msg) {",
            "if (!condition) throw new Error(msg || \"Assertion failed\");",
            "function readFile(relPath) {",
            "return fs.readFileSync(path.join(SUITE_DIR, relPath), \"utf8\");",
            "function reset() {",
            "C.reset();",
            "return C;",
            "var gbLog = globalThis.gbLog || { debug: function (line) { console.log(line); } };",
            "function report() {",
            "SLIDES CHART HELPERS — OFFLINE TEST RESULTS",
            "process.exitCode = FAIL > 0 ? 1 : 0;",
            "function finish() {",
            "report();",
        ],
        "chart harness test/report contract",
    );
    ordered_all(
        &h,
        &[
            "module.exports = {",
            "test: test,",
            "assert: assert,",
            "readFile: readFile,",
            "C: C,",
            "sandbox: loaded.sandbox,",
            "reset: reset,",
            "finish: finish,",
            "SUITE_DIR: SUITE_DIR,",
            "MODULE_RELS: MODULE_RELS,",
        ],
        "chart harness exports",
    );
}
